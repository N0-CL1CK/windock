//! Movimento da ilha: uma mola que passa um pouco do ponto e volta. Só matemática.

use std::time::Duration;

const STIFFNESS: f32 = 420.0;
const DAMPING: f32 = 32.0;
/// Passo do cálculo, em segundos: igual em qualquer taxa de atualização do monitor.
const STEP: f32 = 0.004;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub value: f32,
    velocity: f32,
}

impl Spring {
    pub fn new(value: f32) -> Self {
        Self { value, velocity: 0.0 }
    }

    /// Aproxima de `target`. Informa se ainda há movimento.
    pub fn step(&mut self, target: f32, elapsed: Duration) -> bool {
        let mut left = elapsed.as_secs_f32();
        while left > 0.0 {
            let step = left.min(STEP);
            self.velocity += ((target - self.value) * STIFFNESS - self.velocity * DAMPING) * step;
            self.value += self.velocity * step;
            left -= step;
        }
        if (target - self.value).abs() < 0.2 && self.velocity.abs() < 4.0 {
            *self = Self::new(target);
        }
        self.value != target
    }
}

/// Altura, de 0 a 1, de cada barra do indicador de som depois de `seconds` tocando. `beat` vai de 0,
/// com as barras baixas e paradas, a 1. Duas ondas somadas: sem bicos e sem repetição aparente.
pub fn levels(seconds: f32, beat: f32) -> [f32; 4] {
    const REST: f32 = 0.2;
    [(8.2, 0.0), (10.9, 1.9), (9.4, 3.7), (12.1, 5.2)].map(|(speed, shift)| {
        let (fast, slow) = ((seconds * speed + shift).sin(), (seconds * speed * 0.43 + 2.0 * shift).sin());
        REST + (1.0 - REST) * beat * (0.5 + 0.3 * fast + 0.2 * slow)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_overshoots_a_little_and_stops() {
        for rate in [60, 300] {
            let mut spring = Spring::new(100.0);
            let (mut peak, mut frames) = (0.0f32, 0);
            while spring.step(300.0, Duration::from_secs(1) / rate) {
                peak = peak.max(spring.value);
                frames += 1;
                assert!(frames < rate, "não parou em 1 s a {rate} Hz");
            }
            assert_eq!(spring.value, 300.0);
            assert!((300.0..312.0).contains(&peak), "{peak}");
        }
    }

    #[test]
    fn levels_move_smoothly_in_range() {
        const FRAME: f32 = 1.0 / 60.0;
        for step in 0..3000 {
            let (now, next) = (levels(step as f32 * FRAME, 1.0), levels((step + 1) as f32 * FRAME, 1.0));
            assert!(now.iter().all(|level| (0.2..=1.0).contains(level)));
            // Nenhum salto visível entre dois quadros.
            assert!(now.iter().zip(next).all(|(now, next)| (now - next).abs() < 0.08));
        }
        assert_eq!(levels(3.0, 0.0), [0.2; 4]);
    }
}
