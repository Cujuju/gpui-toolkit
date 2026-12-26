use gpui::{App, Context, Task, Window};
use std::{cell::RefCell, rc::Rc, time::Duration};

type Callback = Box<dyn FnOnce(&mut App)>;

#[derive(Default)]
pub struct Debounce {
    pending: Rc<RefCell<Option<Callback>>>,
    timer: Option<Task<()>>,
}

impl Debounce {
    pub fn is_pending(&self) -> bool {
        self.pending.borrow().is_some()
    }
    pub fn cancel(&mut self) {
        self.timer.take();
        self.pending.borrow_mut().take();
    }
    pub fn flush(&mut self, cx: &mut App) {
        self.timer.take();
        let callback = self.pending.borrow_mut().take();
        if let Some(callback) = callback {
            callback(cx);
        }
    }
    pub fn call(&mut self, delay: Duration, cx: &App, callback: impl FnOnce(&mut App) + 'static) {
        self.cancel();
        *self.pending.borrow_mut() = Some(Box::new(callback));
        let weak = Rc::downgrade(&self.pending);
        let timer = cx.background_executor().timer(delay);
        self.timer = Some(cx.spawn(async move |cx| {
            timer.await;
            if let Some(callback) = weak.upgrade().and_then(|p| p.borrow_mut().take()) {
                cx.update(callback);
            }
        }));
    }
}

pub struct Debounced<T> {
    pub value: T,
    debounce: Debounce,
}

impl<T: 'static> Debounced<T> {
    pub fn new(value: T) -> Self {
        Self {
            value,
            debounce: Debounce::default(),
        }
    }
    pub fn set(&mut self, value: T, delay: Duration, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        self.debounce.call(delay, cx, move |cx| {
            weak.update(cx, |s, cx| {
                s.value = value;
                cx.notify();
            })
            .ok();
        });
    }
}

#[derive(Default)]
pub struct AfterFrame {
    token: Rc<()>,
}

impl AfterFrame {
    pub fn cancel(&mut self) {
        self.token = Rc::new(());
    }
    pub fn schedule(
        &mut self,
        window: &Window,
        callback: impl FnOnce(&mut Window, &mut App) + 'static,
    ) {
        self.cancel();
        let token = Rc::downgrade(&self.token);
        window.on_next_frame(move |w, cx| {
            if token.upgrade().is_some() {
                callback(w, cx);
            }
        });
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Loading,
    Done,
    Error,
}

pub struct AsyncStatus<T, E = String> {
    pub status: Status,
    pub result: Option<T>,
    pub error: Option<E>,
    pub reset_delay: Duration,
    pub reset_on_error: bool,
    generation: Rc<()>,
    reset_timer: Debounce,
}

impl<T, E> Default for AsyncStatus<T, E> {
    fn default() -> Self {
        Self {
            status: Status::Idle,
            result: None,
            error: None,
            reset_delay: Duration::from_secs(2),
            reset_on_error: true,
            generation: Rc::new(()),
            reset_timer: Debounce::default(),
        }
    }
}

impl<T: Clone + 'static, E: Clone + 'static> AsyncStatus<T, E> {
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.invalidate();
        self.status = Status::Idle;
        self.result = None;
        cx.notify();
    }
    fn invalidate(&mut self) {
        self.generation = Rc::new(());
        self.reset_timer.cancel();
        self.error = None;
    }

    /// Detach or await the task. Superseded runs still return their own outcome.
    pub fn run(
        &mut self,
        future: impl Future<Output = Result<T, E>> + 'static,
        cx: &mut Context<Self>,
    ) -> Task<Result<T, E>> {
        self.invalidate();
        self.status = Status::Loading;
        cx.notify();
        let generation = Rc::downgrade(&self.generation);
        cx.spawn(async move |weak, cx| {
            let outcome = future.await;
            if generation.upgrade().is_some() {
                weak.update(cx, |s, cx| s.complete(outcome.clone(), cx))
                    .ok();
            }
            outcome
        })
    }

    fn complete(&mut self, outcome: Result<T, E>, cx: &mut Context<Self>) {
        match outcome {
            Ok(value) => {
                self.result = Some(value);
                self.status = Status::Done;
            }
            Err(error) => {
                self.error = Some(error);
                self.status = Status::Error;
            }
        }
        cx.notify();
        if self.status == Status::Done || self.reset_on_error {
            let weak = cx.weak_entity();
            self.reset_timer.call(self.reset_delay, cx, move |cx| {
                weak.update(cx, |s, cx| {
                    s.status = Status::Idle;
                    s.error = None;
                    cx.notify();
                })
                .ok();
            });
        }
    }
}
