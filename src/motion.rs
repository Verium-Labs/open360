use std::time::Instant;

#[derive(Default)]
pub struct Motion {
    pub fraction: [f32; 19],
    changes: [Option<(f32, bool, Instant)>; 19],
}
impl Motion {
    pub fn advance(
        &mut self,
        values: &super::Values,
        view: bool,
        image: bool,
        now: Instant,
    ) -> bool {
        let mut running = false;
        for i in [3, 7, 13, 15, 17, 18] {
            let target = match i {
                17 => view,
                18 => image,
                _ => values[i] == super::LIMITS[i].1,
            };
            let end = if target { 1. } else { 0. };
            let change = &mut self.changes[i];
            if change.is_none() {
                self.fraction[i] = end;
            }
            if change.is_none_or(|(_, goal, _)| goal != target) {
                *change = Some((self.fraction[i], target, now));
            }
            let (start, _, time) = change.unwrap();
            let t = (now.duration_since(time).as_secs_f32() / if i < 17 { 0.155 } else { 0.215 })
                .min(1.);
            running |= start != end && t < 1.;
            self.fraction[i] = if t >= 1. {
                end
            } else {
                start + (end - start) * t * t * (3. - 2. * t)
            };
        }
        running
    }
}
#[test]
fn reversible() {
    let now = Instant::now();
    let mut m = Motion::default();
    let mut v = super::DEFAULT;
    assert!(!m.advance(&v, false, true, now));
    v[7] = 0;
    assert!(m.advance(&v, true, false, now));
    let later = now + std::time::Duration::from_millis(80);
    m.advance(&v, true, false, later);
    let x = m.fraction[17];
    assert!(x > 0. && x < 1. && m.fraction[7] < 1.);
    m.advance(&v, false, true, later);
    assert_eq!(m.fraction[17], x);
    assert!(!m.advance(&v, false, true, later + std::time::Duration::from_secs(1)));
    assert_eq!(m.fraction[17], 0.);
}
