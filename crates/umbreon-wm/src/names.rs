//! A list of names, as Windows' newer functions want it.
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering::*};
use windows::Win32::Foundation::E_BOUNDS;
use windows::core::*;
use windows_collections::*;

pub fn names(all: &[&str]) -> IIterable<HSTRING> {
    ComObject::new(Names(all.iter().map(|s| HSTRING::from(*s)).collect())).into_interface()
}

struct Names(Vec<HSTRING>);

struct Walk(Vec<HSTRING>, AtomicUsize);

windows_core::implement_decl! {
    impl Names as Names_Impl: [IIterable<HSTRING>]
}

windows_core::implement_decl! {
    impl Walk as Walk_Impl: [IIterator<HSTRING>]
}

impl IIterable_Impl<HSTRING> for Names_Impl {
    fn First(&self) -> Result<IIterator<HSTRING>> {
        Ok(ComObject::new(Walk(self.0.clone(), AtomicUsize::new(0))).into_interface())
    }
}

impl IIterator_Impl<HSTRING> for Walk_Impl {
    fn Current(&self) -> Result<HSTRING> {
        self.0.get(self.1.load(Relaxed)).cloned().ok_or(E_BOUNDS.into())
    }
    fn HasCurrent(&self) -> Result<bool> {
        Ok(self.1.load(Relaxed) < self.0.len())
    }
    fn MoveNext(&self) -> Result<bool> {
        Ok(self.1.fetch_add(1, Relaxed) + 1 < self.0.len())
    }
    fn GetMany(&self, to: &mut [HSTRING]) -> Result<u32> {
        let from = self.1.load(Relaxed).min(self.0.len());
        let n = to.len().min(self.0.len() - from);
        to[..n].clone_from_slice(&self.0[from..from + n]);
        self.1.store(from + n, Relaxed);
        Ok(n as u32)
    }
}
