//! Buttons from `gizlet-device-input`: the keyboard, gamepads and, on Gizlet
//! OS, the handheld's own evdev devices, through the player's mapping
//! (`GIZLET_INPUT_CONFIG`), the defaults and Gizlet OS's A/B setting
//! (`GIZLET_SWAP_AB`).

use gizlet_device_input::{self as device, Button as DeviceButton, Frame, Input};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    L,
    R,
}

const ALL: [Button; 10] = [
    Button::Up,
    Button::Down,
    Button::Left,
    Button::Right,
    Button::A,
    Button::B,
    Button::X,
    Button::Y,
    Button::L,
    Button::R,
];

/// The left stick also steers menus past this far, and never inside the dead zone.
const STICK: f32 = 0.55;

impl Button {
    fn device(self) -> DeviceButton {
        match self {
            Button::Up => DeviceButton::Up,
            Button::Down => DeviceButton::Down,
            Button::Left => DeviceButton::Left,
            Button::Right => DeviceButton::Right,
            Button::A => DeviceButton::A,
            Button::B => DeviceButton::B,
            Button::X => DeviceButton::X,
            Button::Y => DeviceButton::Y,
            Button::L => DeviceButton::L1,
            Button::R => DeviceButton::R1,
        }
    }
}

pub struct Controls {
    input: Input,
    held: [f32; 10],
    pressed: [bool; 10],
}

fn index(b: Button) -> usize {
    ALL.iter().position(|&x| x == b).unwrap()
}

impl Controls {
    pub fn new() -> Controls {
        Controls::with_input(Input::default())
    }

    fn with_input(input: Input) -> Controls {
        Controls { input, held: [0.0; 10], pressed: [false; 10] }
    }

    /// Whether controller A and B are swapped (`GIZLET_SWAP_AB=1`, unless a
    /// configuration file decides them itself).
    pub fn swap_ab(&self) -> bool {
        let config = &self.input.config;
        !config.from_file
            && device::position_index("south")
                .is_some_and(|south| config.gamepad[DeviceButton::A as usize].contains(&south))
    }

    /// Reads the controls once per frame.
    pub fn poll(&mut self, dt: f32, time: f64) {
        let frame = self.input.read(time, false);
        self.update(&frame, dt);
    }

    fn update(&mut self, frame: &Frame, dt: f32) {
        let dt = dt.max(1e-4);
        let stick = STICK.max(self.input.config.deadzone[0]);
        let (lx, ly) = frame.mapped.raw[0];
        for (i, &b) in ALL.iter().enumerate() {
            let db = b.device();
            let down = frame.mapped.down(db)
                || match b {
                    Button::Up => ly < -stick,
                    Button::Down => ly > stick,
                    Button::Left => lx < -stick,
                    Button::Right => lx > stick,
                    _ => false,
                };
            let tap = frame.presses[db as usize];
            let was = self.held[i];
            if tap {
                self.held[i] = if down { dt } else { 0.0 };
                self.pressed[i] = true;
            } else if down {
                self.held[i] = was + dt;
                let first = was == 0.0;
                // Directions repeat while held: after 0.35 s, eight times a second.
                let repeat =
                    matches!(b, Button::Up | Button::Down | Button::Left | Button::Right | Button::L | Button::R)
                        && was > 0.35
                        && ((was - 0.35) / 0.125).floor() != ((self.held[i] - 0.35) / 0.125).floor();
                self.pressed[i] = first || repeat;
            } else {
                self.held[i] = 0.0;
                self.pressed[i] = false;
            }
        }
    }

    pub fn pressed(&self, b: Button) -> bool {
        self.pressed[index(b)]
    }

    /// Whether any button was pressed this frame.
    pub fn any(&self) -> bool {
        self.pressed.iter().any(|&p| p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gizlet_device_input::{InputConfig, Pad, Raw};

    fn frame(config: &InputConfig, keys: &[&str], pad: Option<Pad>) -> Frame {
        let mut raw = Raw::default();
        for key in keys {
            raw.set_key(key);
        }
        raw.pads.extend(pad);
        Frame { mapped: config.resolve(&raw), ..Frame::default() }
    }

    #[test]
    fn default_keys_follow_device_input_and_ignore_reserved_keys() {
        let config = InputConfig::default();
        let mut controls = Controls::with_input(Input::new(config.clone()));
        let cases = [
            ("ArrowUp", Button::Up),
            ("KeyW", Button::Up),
            ("ArrowDown", Button::Down),
            ("KeyS", Button::Down),
            ("ArrowLeft", Button::Left),
            ("KeyA", Button::Left),
            ("ArrowRight", Button::Right),
            ("KeyD", Button::Right),
            ("Space", Button::A),
            ("Enter", Button::A),
            ("KeyK", Button::A),
            ("Backspace", Button::B),
            ("KeyJ", Button::B),
            ("KeyI", Button::X),
            ("KeyU", Button::Y),
            ("KeyQ", Button::L),
            ("KeyE", Button::R),
        ];
        for (key, button) in cases {
            controls.update(&frame(&config, &[key], None), 1.0 / 60.0);
            assert!(controls.pressed(button), "{key} should press {button:?}");
            controls.update(&Frame::default(), 1.0 / 60.0);
        }

        for reserved in ["Escape", "Tab"] {
            controls.update(&frame(&config, &[reserved], None), 1.0 / 60.0);
            assert!(!controls.any(), "{reserved} must not press any button");
        }
    }

    #[test]
    fn custom_config_replaces_defaults_and_ignores_swap_ab() {
        let mut config = InputConfig::parse(r#"{"version":1,"keyboard":{"a":["KeyF"],"b":["KeyG"]}}"#).unwrap();
        config.swap_ab(true);
        let mut controls = Controls::with_input(Input::new(config.clone()));
        assert!(!controls.swap_ab());

        controls.update(&frame(&config, &["KeyF"], None), 1.0 / 60.0);
        assert!(controls.pressed(Button::A));
        controls.update(&frame(&config, &["KeyG"], None), 1.0 / 60.0);
        assert!(controls.pressed(Button::B));
        controls.update(&frame(&config, &["Space", "Backspace"], None), 1.0 / 60.0);
        assert!(!controls.any());
    }

    #[test]
    fn swap_ab_swaps_controller_face_buttons_only() {
        let mut config = InputConfig::default();
        assert!(!Controls::with_input(Input::new(config.clone())).swap_ab());

        config.swap_ab(true);
        let mut controls = Controls::with_input(Input::new(config.clone()));
        assert!(controls.swap_ab());

        let mut east = Pad::default();
        east.buttons[device::position_index("east").unwrap()] = true;
        controls.update(&frame(&config, &[], Some(east)), 1.0 / 60.0);
        assert!(controls.pressed(Button::B) && !controls.pressed(Button::A));

        let mut south = Pad::default();
        south.buttons[device::position_index("south").unwrap()] = true;
        controls.update(&frame(&config, &[], Some(south)), 1.0 / 60.0);
        assert!(controls.pressed(Button::A) && !controls.pressed(Button::B));

        controls.update(&Frame::default(), 1.0 / 60.0);
        controls.update(&frame(&config, &["KeyK"], None), 1.0 / 60.0);
        assert!(controls.pressed(Button::A), "keyboard A stays unswapped");
    }

    #[test]
    fn left_stick_navigates_past_threshold_and_deadzone() {
        let mut config = InputConfig::default();
        config.deadzone[0] = 0.7;
        let mut controls = Controls::with_input(Input::new(config.clone()));

        let mut pad = Pad::default();
        pad.axes[1] = 0.6;
        controls.update(&frame(&config, &[], Some(pad)), 1.0 / 60.0);
        assert!(!controls.pressed(Button::Down), "inside deadzone");

        pad.axes[1] = 0.8;
        controls.update(&frame(&config, &[], Some(pad)), 1.0 / 60.0);
        assert!(controls.pressed(Button::Down));
    }

    #[test]
    fn quick_tap_between_polls_fires_once() {
        let mut controls = Controls::with_input(Input::new(InputConfig::default()));
        let mut tapped = Frame::default();
        tapped.presses[DeviceButton::A as usize] = true;
        controls.update(&tapped, 0.0);
        assert!(controls.pressed(Button::A));

        controls.update(&Frame::default(), 1.0 / 60.0);
        assert!(!controls.pressed(Button::A));

        // A press that is still held on the next frame must not double-fire.
        let mut held_tap = Frame::default();
        held_tap.presses[DeviceButton::A as usize] = true;
        held_tap.mapped.buttons[DeviceButton::A as usize] = true;
        controls.update(&held_tap, 0.0);
        assert!(controls.pressed(Button::A));

        let mut still_held = Frame::default();
        still_held.mapped.buttons[DeviceButton::A as usize] = true;
        controls.update(&still_held, 1.0 / 60.0);
        assert!(!controls.pressed(Button::A));
    }

    #[test]
    fn directions_and_shoulders_repeat_while_face_buttons_do_not() {
        let config = InputConfig::default();
        let mut controls = Controls::with_input(Input::new(config.clone()));
        let held = frame(&config, &["ArrowDown", "KeyQ", "KeyK"], None);

        let (mut downs, mut ls, mut a_count) = (0usize, 0usize, 0usize);
        for _ in 0..60 {
            controls.update(&held, 1.0 / 60.0);
            downs += usize::from(controls.pressed(Button::Down));
            ls += usize::from(controls.pressed(Button::L));
            a_count += usize::from(controls.pressed(Button::A));
        }
        assert!(downs >= 5, "Down should repeat while held, got {downs}");
        assert_eq!(ls, downs, "L should repeat at the same cadence as Down");
        assert_eq!(a_count, 1, "A must not repeat while held");

        controls.update(&Frame::default(), 1.0 / 60.0);
        assert!(!controls.any());
    }
}
