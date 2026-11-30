//! Keyboard map and the `Action` type shared with the panels.

use eframe::egui::{self, Event, Key, Modifiers};
use tiltrs_core::{ANGLE_STEP_DEG, AspectPreset};

/// Angle step with Shift held, in degrees.
const BIG_STEP_DEG: f64 = 1.0;

/// Something the user asked for, from a key or a button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    OpenFolder,
    Prev,
    Next,
    SaveCopy,
    Overwrite,
    Skip,
    Reset,
    Turn { clockwise: bool },
    Nudge(f64),
    SetAngle(f64),
    SetAspect(AspectPreset),
    ToggleSwap,
}

/// Read the shortcuts of this frame, in the order the user pressed them. The
/// caller must not call this while a modal is open. Returns nothing while a
/// widget has the keyboard focus.
pub fn poll(ctx: &egui::Context) -> Vec<Action> {
    let mut actions = Vec::new();
    if ctx.egui_wants_keyboard_input() {
        return actions;
    }
    ctx.input_mut(|i| {
        i.events.retain(|event| {
            let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            let Some(action) = action_for(*key, *modifiers) else {
                return true;
            };
            // A held key repeats only where that cannot save or lose anything.
            let may_repeat = matches!(action, Action::Prev | Action::Next | Action::Nudge(_));
            if !repeat || may_repeat {
                actions.push(action);
            }
            false
        });
    });
    actions
}

fn action_for(key: Key, m: Modifiers) -> Option<Action> {
    if m.command {
        return (key == Key::O).then_some(Action::OpenFolder);
    }
    if m.ctrl || m.alt {
        return None;
    }
    let step = if m.shift {
        BIG_STEP_DEG
    } else {
        ANGLE_STEP_DEG
    };
    Some(match key {
        Key::ArrowLeft => Action::Prev,
        Key::ArrowRight => Action::Next,
        Key::ArrowUp => Action::Nudge(step),
        Key::ArrowDown => Action::Nudge(-step),
        Key::S if m.shift => Action::Overwrite,
        Key::S => Action::SaveCopy,
        Key::Space => Action::Skip,
        Key::R => Action::Reset,
        Key::OpenBracket => Action::Turn { clockwise: false },
        Key::CloseBracket => Action::Turn { clockwise: true },
        _ => return None,
    })
}
