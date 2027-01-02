use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// Generation-tagged slot handle into the thread-local reactive arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SlotKey {
    pub(crate) id: u32,
    pub(crate) generation: u64,
}

struct ArenaSlot {
    generation: u64,
    entry: Option<Rc<dyn Any>>,
}

struct Arena {
    slots: Vec<ArenaSlot>,
    free_list: Vec<u32>,
}

impl Arena {
    const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_list: Vec::new(),
        }
    }

    fn alloc(&mut self, entry: Rc<dyn Any>) -> SlotKey {
        if let Some(id) = self.free_list.pop() {
            let slot = &mut self.slots[id as usize];
            debug_assert!(slot.entry.is_none(), "free list pointed to occupied slot");
            slot.entry = Some(entry);
            SlotKey {
                id,
                generation: slot.generation,
            }
        } else {
            let id = u32::try_from(self.slots.len()).expect("reactive arena capacity exceeded");
            let generation = 1;
            self.slots.push(ArenaSlot {
                generation,
                entry: Some(entry),
            });
            SlotKey { id, generation }
        }
    }

    fn get_erased(&self, key: SlotKey) -> Option<Rc<dyn Any>> {
        let slot = self.slots.get(key.id as usize)?;
        if slot.generation != key.generation {
            return None;
        }
        slot.entry.as_ref().map(Rc::clone)
    }

    fn is_alive(&self, key: SlotKey) -> bool {
        self.slots
            .get(key.id as usize)
            .is_some_and(|slot| slot.generation == key.generation && slot.entry.is_some())
    }

    fn remove_erased(&mut self, key: SlotKey) -> Option<Rc<dyn Any>> {
        let slot = self.slots.get_mut(key.id as usize)?;
        if slot.generation != key.generation {
            return None;
        }
        let removed = slot.entry.take()?;
        slot.generation = slot.generation.wrapping_add(1).max(1);
        self.free_list.push(key.id);
        Some(removed)
    }
}

thread_local! {
    static ARENA: RefCell<Arena> = const { RefCell::new(Arena::new()) };
}

pub(crate) fn alloc<V: 'static>(value: Rc<V>) -> SlotKey {
    let erased: Rc<dyn Any> = value;
    ARENA.with(|arena| arena.borrow_mut().alloc(erased))
}

pub(crate) fn get<V: 'static>(key: SlotKey) -> Option<Rc<V>> {
    // Release the arena borrow before downcasting or running any caller code.
    let erased = ARENA.with(|arena| arena.borrow().get_erased(key))?;
    erased.downcast::<V>().ok()
}

pub(crate) fn is_alive(key: SlotKey) -> bool {
    ARENA.with(|arena| arena.borrow().is_alive(key))
}

pub(crate) fn remove(key: SlotKey) -> bool {
    // Release the mutable arena borrow before dropping the stored value so Drop impls can
    // re-entrantly read, create, or dispose other signals without BorrowMutError.
    let removed = ARENA.with(|arena| arena.borrow_mut().remove_erased(key));
    let existed = removed.is_some();
    drop(removed);
    existed
}

pub(crate) fn remove_typed<V: 'static>(key: SlotKey) -> Option<Rc<V>> {
    let removed = ARENA.with(|arena| arena.borrow_mut().remove_erased(key))?;
    removed.downcast::<V>().ok()
}
