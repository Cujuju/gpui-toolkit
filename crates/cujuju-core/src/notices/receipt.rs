use std::{
    cell::RefCell,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

#[derive(Default)]
struct State {
    delivered: Option<bool>,
    waker: Option<Waker>,
}

/// Resolves after paint. Pending receipts follow their keyed replacement.
#[must_use]
pub struct Receipt {
    pub id: u64,
    state: Rc<RefCell<State>>,
}

pub(super) struct Resolver(Rc<RefCell<State>>);
impl Receipt {
    pub(super) fn new(id: u64) -> (Self, Resolver) {
        let state = Rc::default();
        (
            Self {
                id,
                state: Rc::clone(&state),
            },
            Resolver(state),
        )
    }
    pub fn delivered(&self) -> Option<bool> {
        self.state.borrow().delivered
    }
}

impl Future for Receipt {
    type Output = bool;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<bool> {
        let mut state = self.state.borrow_mut();
        if let Some(delivered) = state.delivered {
            return Poll::Ready(delivered);
        }
        state.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

impl Resolver {
    fn finish(&self, delivered: bool) {
        let wake = {
            let mut state = self.0.borrow_mut();
            if state.delivered.is_some() {
                return;
            }
            state.delivered = Some(delivered);
            state.waker.take()
        };
        if let Some(waker) = wake {
            waker.wake();
        }
    }
    pub fn painted(self) {
        self.finish(true);
    }
}
impl Drop for Resolver {
    fn drop(&mut self) {
        self.finish(false);
    }
}
