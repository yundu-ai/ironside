//! Persistent session registry and shared compiled-schema stateless adapter for Streamable HTTP `/mcp`.

use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ironside_core::agent::Actor;
use ironside_kernel::{KernelChangeEvent, KernelHandle};
use tokio::sync::watch;

use crate::jsonrpc::{JsonRpcNotification, JsonRpcRequest, JsonRpcResponse};
use crate::mcp::{McpActionCache, McpServerAdapter};
use crate::telemetry::NoopProtocolTelemetry;

/// Error returned when looking up or deleting an MCP session by `Mcp-Session-Id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionLookupError {
    NotFound,
    Forbidden,
}

/// Persistent Streamable HTTP MCP session holding per-session subscriptions and adapter state.
pub(crate) struct McpSessionEntry {
    pub(crate) id: String,
    actor: Actor,
    adapter: Mutex<McpServerAdapter>,
    last_active: Mutex<Instant>,
    closed_tx: watch::Sender<bool>,
}

impl McpSessionEntry {
    fn new(id: String, actor: Actor, adapter: McpServerAdapter, now: Instant) -> Self {
        let (closed_tx, _) = watch::channel(false);
        Self {
            id,
            actor,
            adapter: Mutex::new(adapter),
            last_active: Mutex::new(now),
            closed_tx,
        }
    }

    pub(crate) fn touch(&self, now: Instant) {
        if let Ok(mut guard) = self.last_active.lock() {
            *guard = now;
        }
    }

    fn last_active(&self) -> Instant {
        self.last_active
            .lock()
            .map(|guard| *guard)
            .unwrap_or_else(|_| Instant::now())
    }

    fn is_expired(&self, now: Instant, idle_ttl: Duration) -> bool {
        now.saturating_duration_since(self.last_active()) >= idle_ttl
    }

    pub(crate) fn handle_request(&self, request: JsonRpcRequest) -> Option<JsonRpcResponse> {
        let mut guard = self
            .adapter
            .lock()
            .expect("mcp session adapter mutex poisoned");
        guard.handle_request(request)
    }

    pub(crate) fn notifications_for_change(
        &self,
        event: &KernelChangeEvent,
    ) -> Vec<JsonRpcNotification> {
        let guard = self
            .adapter
            .lock()
            .expect("mcp session adapter mutex poisoned");
        guard.notifications_for_change(event)
    }

    pub(crate) fn subscribe_closed(&self) -> watch::Receiver<bool> {
        self.closed_tx.subscribe()
    }

    pub(crate) fn close(&self) {
        if let Ok(mut guard) = self.adapter.lock() {
            guard.clear_subscriptions();
        }
        let _ = self.closed_tx.send(true);
    }
}

/// Bounded HTTP gateway session registry plus a shared stateless adapter whose compiled JSON
/// Schema action cache is reused across both stateless and session-backed `/mcp` requests.
pub(crate) struct McpSessionStore {
    kernel: KernelHandle,
    shared_action_cache: Arc<McpActionCache>,
    stateless_adapter: McpServerAdapter,
    sessions: RwLock<HashMap<String, Arc<McpSessionEntry>>>,
    max_sessions: usize,
    idle_ttl: Duration,
    next_seq: AtomicU64,
    session_salt: u64,
}

impl McpSessionStore {
    pub(crate) fn new(kernel: KernelHandle, max_sessions: usize, idle_ttl: Duration) -> Self {
        let shared_action_cache = Arc::new(McpActionCache::new());
        let stateless_adapter = McpServerAdapter::with_shared_cache(
            kernel.clone(),
            Actor::system("mcp-stateless"),
            Arc::clone(&shared_action_cache),
            Arc::new(NoopProtocolTelemetry),
        );
        let session_salt = derive_salt();
        Self {
            kernel,
            shared_action_cache,
            stateless_adapter,
            sessions: RwLock::new(HashMap::new()),
            max_sessions: max_sessions.max(1),
            idle_ttl: idle_ttl.max(Duration::from_millis(1)),
            next_seq: AtomicU64::new(1),
            session_salt,
        }
    }

    /// Executes a stateless MCP request on behalf of `actor`, reusing the shared compiled
    /// action schema cache without creating a session entry.
    pub(crate) fn handle_stateless(
        &self,
        actor: &Actor,
        request: JsonRpcRequest,
    ) -> Option<JsonRpcResponse> {
        self.stateless_adapter
            .handle_stateless_request(actor, request)
    }

    /// Allocates a new persistent MCP session bound to `actor`, evicting idle/LRU entries if needed.
    pub(crate) fn create_session(&self, actor: Actor) -> Arc<McpSessionEntry> {
        let now = Instant::now();
        let id = self.generate_session_id();
        let adapter = McpServerAdapter::with_shared_cache(
            self.kernel.clone(),
            actor.clone(),
            Arc::clone(&self.shared_action_cache),
            Arc::new(NoopProtocolTelemetry),
        );
        let entry = Arc::new(McpSessionEntry::new(id.clone(), actor, adapter, now));

        let evicted = {
            let mut map = self
                .sessions
                .write()
                .expect("mcp session store lock poisoned");
            let mut removed = self.evict_expired_locked(&mut map, now);
            while map.len() >= self.max_sessions {
                if let Some(oldest_id) = find_lru_session_id(&map)
                    && let Some(old_entry) = map.remove(&oldest_id)
                {
                    removed.push(old_entry);
                } else {
                    break;
                }
            }
            map.insert(id, Arc::clone(&entry));
            removed
        };

        for old in evicted {
            old.close();
        }
        entry
    }

    /// Looks up a live session, enforcing idle TTL and owner-actor isolation.
    pub(crate) fn get_session(
        &self,
        session_id: &str,
        actor: &Actor,
    ) -> Result<Arc<McpSessionEntry>, SessionLookupError> {
        let now = Instant::now();
        let candidate = {
            let map = self
                .sessions
                .read()
                .expect("mcp session store lock poisoned");
            map.get(session_id).cloned()
        };

        let Some(entry) = candidate else {
            return Err(SessionLookupError::NotFound);
        };

        if entry.is_expired(now, self.idle_ttl) {
            let removed = {
                let mut map = self
                    .sessions
                    .write()
                    .expect("mcp session store lock poisoned");
                let mut evicted = self.evict_expired_locked(&mut map, now);
                if let Some(stale) = map.remove(session_id) {
                    evicted.push(stale);
                }
                evicted
            };
            for old in removed {
                old.close();
            }
            return Err(SessionLookupError::NotFound);
        }

        if entry.actor != *actor {
            return Err(SessionLookupError::Forbidden);
        }

        entry.touch(now);
        Ok(entry)
    }

    /// Terminates a session, clearing its subscriptions and closing any attached `GET /mcp` SSE streams.
    pub(crate) fn delete_session(
        &self,
        session_id: &str,
        actor: &Actor,
    ) -> Result<(), SessionLookupError> {
        let now = Instant::now();
        let (result, to_close) = {
            let mut map = self
                .sessions
                .write()
                .expect("mcp session store lock poisoned");
            let mut evicted = self.evict_expired_locked(&mut map, now);
            let res = match map.get(session_id) {
                None => Err(SessionLookupError::NotFound),
                Some(entry) if entry.actor != *actor => Err(SessionLookupError::Forbidden),
                Some(_) => {
                    if let Some(removed) = map.remove(session_id) {
                        evicted.push(removed);
                    }
                    Ok(())
                }
            };
            (res, evicted)
        };

        for entry in to_close {
            entry.close();
        }
        result
    }

    fn evict_expired_locked(
        &self,
        map: &mut HashMap<String, Arc<McpSessionEntry>>,
        now: Instant,
    ) -> Vec<Arc<McpSessionEntry>> {
        let expired_ids: Vec<String> = map
            .iter()
            .filter(|(_, entry)| entry.is_expired(now, self.idle_ttl))
            .map(|(id, _)| id.clone())
            .collect();
        let mut evicted = Vec::with_capacity(expired_ids.len());
        for id in expired_ids {
            if let Some(entry) = map.remove(&id) {
                evicted.push(entry);
            }
        }
        evicted
    }

    fn generate_session_id(&self) -> String {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let hi = mix_token(self.session_salt, seq, nanos, 0x517c_c1b7_2722_0a95);
        let lo = mix_token(self.session_salt ^ nanos, seq, hi, 0x9e37_79b9_7f4a_7c15);
        format!("mcp-{hi:016x}{lo:016x}")
    }
}

fn find_lru_session_id(map: &HashMap<String, Arc<McpSessionEntry>>) -> Option<String> {
    map.iter()
        .min_by_key(|(_, entry)| entry.last_active())
        .map(|(id, _)| id.clone())
}

fn derive_salt() -> u64 {
    let rs = RandomState::new();
    let mut h = rs.build_hasher();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    h.write_u128(nanos);
    h.write_u32(std::process::id());
    h.finish()
}

fn mix_token(a: u64, b: u64, c: u64, domain: u64) -> u64 {
    let rs = RandomState::new();
    let mut h = rs.build_hasher();
    h.write_u64(a);
    h.write_u64(b);
    h.write_u64(c);
    h.write_u64(domain);
    h.finish()
}
