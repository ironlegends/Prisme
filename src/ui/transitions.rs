//! The native control remains the hit target throughout a transition.
use super::*;
use std::time::{Duration, Instant};
pub(super) const TIMER: usize = 2;
const DURATION: Duration = Duration::from_millis(160);

#[derive(Clone, Copy)]
struct Tween {
    id: u32,
    from: f32,
    to: f32,
    at: Instant,
}

impl Tween {
    fn value(self, now: Instant) -> f32 {
        let u = (now.saturating_duration_since(self.at).as_secs_f32() / DURATION.as_secs_f32())
            .clamp(0., 1.);
        self.to + (self.from - self.to) * (1. - u).powi(3)
    }
}

thread_local! {static RUNNING: RefCell<Vec<Tween>>=const{RefCell::new(Vec::new())};}

pub(super) fn enabled() -> bool {
    let mut yes = 0i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes a BOOL, and never changes the preference.
    unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut yes).cast(), 0) != 0
            && yes != 0
    }
}
pub(super) fn intensity(id: u32, selected: bool) -> f32 {
    RUNNING.with_borrow(|list| {
        list.iter()
            .find(|t| t.id == id)
            .map_or_else(|| f32::from(selected), |t| t.value(Instant::now()))
    })
}
pub(super) fn shade(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let from = ((a >> shift) & 255) as f32;
        let to = ((b >> shift) & 255) as f32;
        ((from + (to - from) * t).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

fn flip(previous: &Widget, current: &Widget) -> Option<(bool, bool)> {
    if previous.pos != current.pos {
        return None;
    }
    let pair = match (&previous.role, &current.role) {
        (Kind::Nav(_, a), Kind::Nav(_, b))
        | (Kind::Switch(a), Kind::Switch(b))
        | (Kind::Tab(a), Kind::Tab(b)) => (*a, *b),
        _ => return None,
    };
    (pair.0 != pair.1).then_some(pair)
}

pub(super) fn sync(hwnd: HWND, prev: &Sheet, next: &[Widget], common: usize) {
    let now = Instant::now();
    let mut allow = None;
    for (i, b) in next
        .iter()
        .enumerate()
        .filter(|(_, w)| matches!(w.role, Kind::Switch(_) | Kind::Nav(..) | Kind::Tab(_)))
    {
        let Some((a, z)) = prev.previous(common, i, b.id).and_then(|old| flip(old, b)) else {
            continue;
        };
        // Play only upon an actual toggle and in a visible window. No idle timer.
        if !*allow.get_or_insert_with(|| {
            enabled() && unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
        }) {
            stop(hwnd);
            return;
        }
        RUNNING.with_borrow_mut(|list| {
            let from = if let Some(i) = list.iter().position(|t| t.id == b.id) {
                list.swap_remove(i).value(now)
            } else {
                f32::from(a)
            };
            if list.is_empty() && unsafe { SetTimer(hwnd, TIMER, 16, None) } == 0 {
                return;
            }
            list.push(Tween {
                id: b.id,
                from,
                to: f32::from(z),
                at: now,
            });
        });
    }
}

pub(super) fn tick(hwnd: HWND) {
    let now = Instant::now();
    let done = RUNNING.with_borrow_mut(|list| {
        list.retain(|t| {
            // Invalidate only this child. The control tree and frame buffer are untouched.
            unsafe {
                let child = GetDlgItem(hwnd, t.id as i32);
                if child.is_null() || IsWindowVisible(child) == 0 {
                    return false;
                }
                InvalidateRect(child, null(), 0);
            }
            now.duration_since(t.at) < DURATION
        });
        list.is_empty()
    });
    if done {
        stop(hwnd);
    }
}
pub(super) fn stop(hwnd: HWND) {
    unsafe {
        KillTimer(hwnd, TIMER);
    }
    RUNNING.with_borrow_mut(Vec::clear)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_states_move_smoothly_reverse_from_the_current_value_and_end_exactly() {
        let now = Instant::now();
        let a = Tween {
            id: 16,
            from: 0.,
            to: 1.,
            at: now,
        };
        let t = now + DURATION / 2;
        let middle = a.value(t);
        assert!(middle > 0.5 && middle < 1.);
        assert_eq!(a.value(now), 0.);
        assert_eq!(a.value(now + DURATION), 1.);
        let b = Tween {
            from: middle,
            to: 0.,
            at: t,
            ..a
        };
        assert_eq!(b.value(t), middle);
        assert!(b.value(t + DURATION / 2) < middle);
        assert_eq!(b.value(t + Duration::from_secs(4)), 0.);
    }
}
