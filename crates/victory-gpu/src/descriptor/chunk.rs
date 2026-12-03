//! A list's unused tail of a descriptor reservation. Ownership of the whole
//! reservation stays in the list's release ledger until GPU completion.

#[derive(Default)]
pub(crate) struct Tail {
    heap: usize,
    id: u64,
    next: u32,
    left: u32,
}

impl Tail {
    pub(crate) fn take(&mut self, heap: usize, id: u64, n: u32) -> Option<u32> {
        if n == 0 || self.heap != heap || self.id != id || self.left < n {
            return None;
        }
        let first = self.next;
        self.next += n;
        self.left -= n;
        Some(first)
    }

    pub(crate) fn set(&mut self, heap: usize, id: u64, first: u32, len: u32) {
        *self = Self { heap, id, next: first, left: len };
    }

    pub(crate) fn clear(&mut self) {
        self.left = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tail_cannot_cross_heaps_generations_or_completion() {
        let mut tail = Tail::default();
        tail.set(10, 20, 100, 64);
        assert_eq!(tail.take(10, 20, 13), Some(100));
        assert_eq!(tail.take(11, 20, 4), None);
        assert_eq!(tail.take(10, 21, 4), None);
        assert_eq!(tail.take(10, 20, 52), None);
        assert_eq!(tail.take(10, 20, 51), Some(113));
        assert_eq!(tail.take(10, 20, 1), None);
        tail.set(10, 20, 200, 64);
        tail.clear();
        assert_eq!(tail.take(10, 20, 1), None);
    }
}
