use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

pub(crate) struct SubscriberNode<F: ?Sized = dyn Fn()> {
    pub(crate) active: Cell<bool>,
    pub(crate) callback: F,
}

impl SubscriberNode {
    pub(crate) fn new(callback: impl Fn() + 'static) -> Rc<Self> {
        Rc::new(SubscriberNode {
            active: Cell::new(true),
            callback,
        })
    }
}

pub(crate) type Callback = Rc<SubscriberNode>;

const NONE: u32 = u32::MAX;

struct SubscriberEntry {
    generation: u32,
    prev: u32,
    next: u32,
    node: Callback,
}

enum Slot {
    Occupied(SubscriberEntry),
    Vacant { next_free: u32 },
}

pub(crate) struct SubscriberList {
    next_generation: u32,
    slots: Vec<Slot>,
    head: u32,
    tail: u32,
    free_head: u32,
    len: usize,
}

impl SubscriberList {
    pub(crate) fn new() -> Self {
        Self {
            next_generation: 1,
            slots: Vec::new(),
            head: NONE,
            tail: NONE,
            free_head: NONE,
            len: 0,
        }
    }

    fn insert(
        &mut self,
        node: Callback,
        list: Weak<RefCell<SubscriberList>>,
    ) -> SingleSubscription {
        let generation = self.next_generation;
        self.next_generation = self.next_generation.wrapping_add(1).max(1);
        let prev = self.tail;
        let entry = SubscriberEntry {
            generation,
            prev,
            next: NONE,
            node: Rc::clone(&node),
        };

        let slot_idx = if self.free_head != NONE {
            let idx = self.free_head as usize;
            let next_free = match self.slots[idx] {
                Slot::Vacant { next_free } => next_free,
                Slot::Occupied(_) => unreachable!("free list pointed to occupied slot"),
            };
            self.free_head = next_free;
            self.slots[idx] = Slot::Occupied(entry);
            idx as u32
        } else {
            let idx = u32::try_from(self.slots.len())
                .ok()
                .filter(|&i| i != NONE)
                .expect("subscriber count exceeds u32::MAX - 1");
            self.slots.push(Slot::Occupied(entry));
            idx
        };

        if prev != NONE {
            if let Slot::Occupied(prev_entry) = &mut self.slots[prev as usize] {
                prev_entry.next = slot_idx;
            }
        } else {
            self.head = slot_idx;
        }
        self.tail = slot_idx;
        self.len += 1;

        SingleSubscription {
            slot_idx,
            generation,
            node,
            list,
        }
    }

    fn remove(&mut self, slot_idx: u32, generation: u32) -> Option<Callback> {
        let idx = slot_idx as usize;
        let matches = matches!(
            self.slots.get(idx),
            Some(Slot::Occupied(entry)) if entry.generation == generation
        );
        if !matches {
            return None;
        }

        let old = std::mem::replace(
            &mut self.slots[idx],
            Slot::Vacant {
                next_free: self.free_head,
            },
        );
        let Slot::Occupied(removed) = old else {
            unreachable!()
        };
        self.free_head = slot_idx;
        self.len -= 1;

        if removed.prev != NONE {
            if let Slot::Occupied(prev_entry) = &mut self.slots[removed.prev as usize] {
                prev_entry.next = removed.next;
            }
        } else {
            self.head = removed.next;
        }
        if removed.next != NONE {
            if let Slot::Occupied(next_entry) = &mut self.slots[removed.next as usize] {
                next_entry.prev = removed.prev;
            }
        } else {
            self.tail = removed.prev;
        }

        Some(removed.node)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(crate) fn snapshot(&self) -> Vec<Callback> {
        let mut out = Vec::with_capacity(self.len);
        let mut cursor = self.head;
        while cursor != NONE {
            if let Slot::Occupied(entry) = &self.slots[cursor as usize] {
                out.push(Rc::clone(&entry.node));
                cursor = entry.next;
            } else {
                break;
            }
        }
        out
    }
}

pub(crate) struct SingleSubscription {
    slot_idx: u32,
    generation: u32,
    node: Callback,
    list: Weak<RefCell<SubscriberList>>,
}

impl SingleSubscription {
    fn unlink(&self) {
        // Release RefMut before dropping the callback in case it captures another Subscription
        // to the same list.
        let removed = self
            .list
            .upgrade()
            .and_then(|list| list.borrow_mut().remove(self.slot_idx, self.generation));
        drop(removed);
    }

    fn cancel(&self) {
        if !self.node.active.replace(false) {
            return;
        }
        self.unlink();
    }
}

enum SubscriptionRepr {
    Empty,
    Single(SingleSubscription),
    Multi(Vec<SingleSubscription>),
}

/// Cancels all associated signal subscriptions when dropped or explicitly unsubscribed via
/// [`Subscription::unsubscribe`].
#[must_use = "dropping a Subscription immediately cancels it"]
pub struct Subscription {
    repr: SubscriptionRepr,
}

impl Subscription {
    pub(crate) fn empty() -> Self {
        Self {
            repr: SubscriptionRepr::Empty,
        }
    }

    pub(crate) fn single(entry: SingleSubscription) -> Self {
        Self {
            repr: SubscriptionRepr::Single(entry),
        }
    }

    pub(crate) fn from_entries(mut entries: Vec<SingleSubscription>) -> Self {
        match entries.len() {
            0 => Self::empty(),
            1 => match entries.pop() {
                Some(only) => Self::single(only),
                None => Self::empty(),
            },
            _ => Self {
                repr: SubscriptionRepr::Multi(entries),
            },
        }
    }

    pub fn unsubscribe(mut self) {
        self.cancel_all();
    }

    fn cancel_all(&mut self) {
        match std::mem::replace(&mut self.repr, SubscriptionRepr::Empty) {
            SubscriptionRepr::Empty => {}
            SubscriptionRepr::Single(entry) => entry.cancel(),
            SubscriptionRepr::Multi(entries) => {
                // Multi entries share one `SubscriberNode`, so `entry.cancel()` would short-circuit
                // after the first slot via `active.replace(false)` and leak the rest; deactivate
                // then unlink every slot.
                for entry in &entries {
                    entry.node.active.set(false);
                }
                for entry in entries {
                    entry.unlink();
                }
            }
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.cancel_all();
    }
}

pub(crate) fn subscribe_list(
    list: &Rc<RefCell<SubscriberList>>,
    node: Callback,
) -> SingleSubscription {
    list.borrow_mut().insert(node, Rc::downgrade(list))
}
