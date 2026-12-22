use crate::protocol::LightState;
use tray_icon::Icon;

const SIZE: u32 = 32;

fn rgb(state: LightState) -> [u8; 3] {
    match state {
        LightState::Busy => [225, 35, 35],
        LightState::Free => [40, 185, 70],
        LightState::Away => [245, 170, 0],
        LightState::Off => [140, 140, 140],
    }
}

/// Gefüllter, kantengeglätteter Kreis mit leicht dunklerem Rand.
pub fn rgba(state: LightState) -> Vec<u8> {
    let [r, g, b] = rgb(state);
    let center = (SIZE as f32 - 1.0) / 2.0;
    let radius = 12.5_f32;
    let mut buf = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let d = (dx * dx + dy * dy).sqrt();
            let alpha = (radius + 0.5 - d).clamp(0.0, 1.0);
            let shade = if d > radius - 1.5 { 0.7 } else { 1.0 };
            buf.extend_from_slice(&[
                (r as f32 * shade) as u8,
                (g as f32 * shade) as u8,
                (b as f32 * shade) as u8,
                (alpha * 255.0) as u8,
            ]);
        }
    }
    buf
}

pub fn for_state(state: LightState) -> Icon {
    Icon::from_rgba(rgba(state), SIZE, SIZE).expect("Icon-Puffer hat die richtige Größe")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_buffer_size_and_transparency() {
        let buf = rgba(LightState::Busy);
        assert_eq!(buf.len(), (SIZE * SIZE * 4) as usize);
        assert_eq!(buf[3], 0, "Ecke ist transparent");
        let mid = ((SIZE / 2 * SIZE + SIZE / 2) * 4) as usize;
        assert_eq!(buf[mid + 3], 255, "Mitte ist deckend");
        assert!(buf[mid] > 200 && buf[mid + 1] < 60, "Mitte ist rot");
    }
}
