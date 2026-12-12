//! Port of the parts of Vinnie Falco's DSPFilters (MIT) that TFAR uses: Butterworth low pass and
//! band pass designs, RBJ low/high pass biquads, cascaded second order sections in Direct Form II.
//!
//! The math follows the C++ line by line so the filters sound exactly like the TeamSpeak plugin's.

use std::f64::consts::{FRAC_PI_2, PI};

#[derive(Debug, Clone, Copy, PartialEq)]
struct C {
    re: f64,
    im: f64,
}

impl C {
    const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }
    fn polar(r: f64, th: f64) -> Self {
        Self::new(r * th.cos(), r * th.sin())
    }
    fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }
    fn norm(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
    fn abs(self) -> f64 {
        self.norm().sqrt()
    }
    fn add(self, o: Self) -> Self {
        Self::new(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: Self) -> Self {
        Self::new(self.re - o.re, self.im - o.im)
    }
    fn mul(self, o: Self) -> Self {
        Self::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    fn scale(self, s: f64) -> Self {
        Self::new(self.re * s, self.im * s)
    }
    fn div(self, o: Self) -> Self {
        let d = o.norm();
        Self::new(
            (self.re * o.re + self.im * o.im) / d,
            (self.im * o.re - self.re * o.im) / d,
        )
    }
    /// Principal square root, as std::sqrt(complex).
    fn sqrt(self) -> Self {
        let r = self.abs();
        if r == 0.0 {
            return Self::new(0.0, 0.0);
        }
        let re = ((r + self.re) / 2.0).sqrt();
        let im = ((r - self.re) / 2.0).sqrt();
        Self::new(re, if self.im < 0.0 { -im } else { im })
    }
    fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }
}

/// addmul(c, v, c1) = c + v * c1
fn addmul(c: C, v: f64, c1: C) -> C {
    c.add(c1.scale(v))
}

/// A pole or zero; None is infinity.
type Pz = Option<C>;

#[derive(Debug, Clone, Copy)]
struct PoleZeroPair {
    p1: Pz,
    z1: Pz,
    p2: Pz,
    z2: Pz,
    single: bool,
}

#[derive(Debug, Clone, Default)]
struct Layout {
    pairs: Vec<PoleZeroPair>,
    num_poles: usize,
    normal_w: f64,
    normal_gain: f64,
}

impl Layout {
    fn add_single(&mut self, pole: Pz, zero: Pz) {
        self.pairs.push(PoleZeroPair {
            p1: pole,
            z1: zero,
            p2: Some(C::new(0.0, 0.0)),
            z2: Some(C::new(0.0, 0.0)),
            single: true,
        });
        self.num_poles += 1;
    }
    fn add_conjugate_pairs(&mut self, pole: C, zero: Pz) {
        self.pairs.push(PoleZeroPair {
            p1: Some(pole),
            z1: zero,
            p2: Some(pole.conj()),
            z2: zero.map(C::conj),
            single: false,
        });
        self.num_poles += 2;
    }
    fn add_pair(&mut self, poles: (C, C), zeros: (C, C)) {
        self.pairs.push(PoleZeroPair {
            p1: Some(poles.0),
            z1: Some(zeros.0),
            p2: Some(poles.1),
            z2: Some(zeros.1),
            single: false,
        });
        self.num_poles += 2;
    }
}

fn analog_low_pass(num_poles: usize) -> Layout {
    let mut l = Layout {
        normal_w: 0.0,
        normal_gain: 1.0,
        ..Layout::default()
    };
    let n2 = 2.0 * num_poles as f64;
    let pairs = num_poles / 2;
    for i in 0..pairs {
        let c = C::polar(1.0, FRAC_PI_2 + (2.0 * i as f64 + 1.0) * PI / n2);
        l.add_conjugate_pairs(c, None);
    }
    if num_poles & 1 == 1 {
        l.add_single(Some(C::new(-1.0, 0.0)), None);
    }
    l
}

fn low_pass_transform(fc: f64, analog: &Layout) -> Layout {
    let f = (PI * fc).tan();
    let tr = |c: Pz| -> C {
        match c {
            None => C::new(-1.0, 0.0),
            Some(c) => {
                let c = c.scale(f);
                C::new(1.0, 0.0).add(c).div(C::new(1.0, 0.0).sub(c))
            }
        }
    };
    let mut d = Layout::default();
    let pairs = analog.num_poles / 2;
    for i in 0..pairs {
        let p = &analog.pairs[i];
        d.add_conjugate_pairs(tr(p.p1), Some(tr(p.z1)));
    }
    if analog.num_poles & 1 == 1 {
        let p = &analog.pairs[pairs];
        d.add_single(Some(tr(p.p1)), Some(tr(p.z1)));
    }
    d.normal_w = analog.normal_w;
    d.normal_gain = analog.normal_gain;
    d
}

fn band_pass_transform(fc: f64, fw: f64, analog: &Layout) -> Layout {
    let ww = 2.0 * PI * fw;
    let mut wc2 = 2.0 * PI * fc - (ww / 2.0);
    let mut wc = wc2 + ww;
    if wc2 < 1e-8 {
        wc2 = 1e-8;
    }
    if wc > PI - 1e-8 {
        wc = PI - 1e-8;
    }
    let a = ((wc + wc2) * 0.5).cos() / ((wc - wc2) * 0.5).cos();
    let b = 1.0 / ((wc - wc2) * 0.5).tan();
    let a2 = a * a;
    let b2 = b * b;
    let ab = a * b;
    let ab_2 = 2.0 * ab;

    let tr = |c: Pz| -> (C, C) {
        let Some(c) = c else {
            return (C::new(-1.0, 0.0), C::new(1.0, 0.0));
        };
        let c = C::new(1.0, 0.0).add(c).div(C::new(1.0, 0.0).sub(c));
        let mut v = C::new(0.0, 0.0);
        v = addmul(v, 4.0 * (b2 * (a2 - 1.0) + 1.0), c);
        v = v.add(C::new(8.0 * (b2 * (a2 - 1.0) - 1.0), 0.0));
        v = v.mul(c);
        v = v.add(C::new(4.0 * (b2 * (a2 - 1.0) + 1.0), 0.0));
        v = v.sqrt();
        let mut u = v.neg();
        u = addmul(u, ab_2, c);
        u = u.add(C::new(ab_2, 0.0));
        v = addmul(v, ab_2, c);
        v = v.add(C::new(ab_2, 0.0));
        let mut d = C::new(0.0, 0.0);
        d = addmul(d, 2.0 * (b - 1.0), c).add(C::new(2.0 * (1.0 + b), 0.0));
        (u.div(d), v.div(d))
    };

    let mut dl = Layout::default();
    let pairs = analog.num_poles / 2;
    for i in 0..pairs {
        let p = &analog.pairs[i];
        let p1 = tr(p.p1);
        let z1 = tr(p.z1);
        dl.add_conjugate_pairs(p1.0, Some(z1.0));
        dl.add_conjugate_pairs(p1.1, Some(z1.1));
    }
    if analog.num_poles & 1 == 1 {
        let poles = tr(analog.pairs[pairs].p1);
        let zeros = tr(analog.pairs[pairs].z1);
        dl.add_pair(poles, zeros);
    }
    let wn = analog.normal_w;
    dl.normal_w = 2.0 * (((wc + wn) * 0.5).tan() * ((wc2 + wn) * 0.5).tan()).sqrt().atan();
    dl.normal_gain = analog.normal_gain;
    dl
}

/// One second order section, coefficients normalised by a0.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    a1: f64,
    a2: f64,
    b0: f64,
    b1: f64,
    b2: f64,
}

impl Biquad {
    fn from_coefficients(a0: f64, a1: f64, a2: f64, b0: f64, b1: f64, b2: f64) -> Self {
        Self {
            a1: a1 / a0,
            a2: a2 / a0,
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
        }
    }

    fn from_pair(p: &PoleZeroPair) -> Self {
        let val = |c: Pz| c.unwrap_or(C::new(-1.0, 0.0));
        if p.single {
            let pole = val(p.p1);
            let zero = val(p.z1);
            return Self::from_coefficients(1.0, -pole.re, 0.0, -zero.re, 1.0, 0.0);
        }
        let (pole1, pole2, zero1, zero2) = (val(p.p1), val(p.p2), val(p.z1), val(p.z2));
        let (a1, a2) = if pole1.im != 0.0 {
            (-2.0 * pole1.re, pole1.norm())
        } else {
            (-(pole1.re + pole2.re), pole1.re * pole2.re)
        };
        let (b1, b2) = if zero1.im != 0.0 {
            (-2.0 * zero1.re, zero1.norm())
        } else {
            (-(zero1.re + zero2.re), zero1.re * zero2.re)
        };
        Self::from_coefficients(1.0, a1, a2, 1.0, b1, b2)
    }

    /// RBJ cookbook low pass.
    #[must_use]
    pub fn rbj_low_pass(sample_rate: f64, cutoff: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * cutoff / sample_rate;
        let (sn, cs) = w0.sin_cos();
        let al = sn / (2.0 * q);
        Self::from_coefficients(
            1.0 + al,
            -2.0 * cs,
            1.0 - al,
            (1.0 - cs) / 2.0,
            1.0 - cs,
            (1.0 - cs) / 2.0,
        )
    }

    /// RBJ cookbook high pass.
    #[must_use]
    pub fn rbj_high_pass(sample_rate: f64, cutoff: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * cutoff / sample_rate;
        let (sn, cs) = w0.sin_cos();
        let al = sn / (2.0 * q);
        Self::from_coefficients(
            1.0 + al,
            -2.0 * cs,
            1.0 - al,
            (1.0 + cs) / 2.0,
            -(1.0 + cs),
            (1.0 + cs) / 2.0,
        )
    }

    fn response(stages: &[Self], normalized_frequency: f64) -> C {
        let w = 2.0 * PI * normalized_frequency;
        let czn1 = C::polar(1.0, -w);
        let czn2 = C::polar(1.0, -2.0 * w);
        let mut ch = C::new(1.0, 0.0);
        let mut cbot = C::new(1.0, 0.0);
        for s in stages {
            let mut ct = C::new(s.b0, 0.0);
            ct = addmul(ct, s.b1, czn1);
            ct = addmul(ct, s.b2, czn2);
            let mut cb = C::new(1.0, 0.0);
            cb = addmul(cb, s.a1, czn1);
            cb = addmul(cb, s.a2, czn2);
            ch = ch.mul(ct);
            cbot = cbot.mul(cb);
        }
        ch.div(cbot)
    }
}

fn cascade(proto: &Layout) -> Vec<Biquad> {
    let num_stages = proto.num_poles.div_ceil(2);
    let mut stages: Vec<Biquad> = proto.pairs[..num_stages]
        .iter()
        .map(Biquad::from_pair)
        .collect();
    let scale = proto.normal_gain / Biquad::response(&stages, proto.normal_w / (2.0 * PI)).abs();
    if let Some(first) = stages.first_mut() {
        first.b0 *= scale;
        first.b1 *= scale;
        first.b2 *= scale;
    }
    stages
}

/// Coefficients of a filter: a cascade of second order sections.
#[derive(Debug, Clone)]
pub struct Design {
    stages: Vec<Biquad>,
}

impl Design {
    /// Butterworth low pass (DSPFilters Butterworth::LowPass::setup(order, rate, cutoff)).
    #[must_use]
    pub fn butterworth_low_pass(order: usize, sample_rate: f64, cutoff: f64) -> Self {
        let analog = analog_low_pass(order);
        Self {
            stages: cascade(&low_pass_transform(cutoff / sample_rate, &analog)),
        }
    }

    /// Butterworth band pass (Butterworth::BandPass::setup(order, rate, centre, width)).
    #[must_use]
    pub fn butterworth_band_pass(order: usize, sample_rate: f64, center: f64, width: f64) -> Self {
        let analog = analog_low_pass(order);
        Self {
            stages: cascade(&band_pass_transform(
                center / sample_rate,
                width / sample_rate,
                &analog,
            )),
        }
    }

    #[must_use]
    pub fn single(b: Biquad) -> Self {
        Self { stages: vec![b] }
    }
}

/// Direct Form II state of one channel through a cascade.
#[derive(Debug, Clone, Default)]
struct ChannelState {
    v: Vec<(f64, f64)>,
}

/// DSPFilters' denormal prevention: a tiny alternating offset added to the first stage.
#[derive(Debug, Clone)]
struct Denormal {
    nv: f64,
}

impl Default for Denormal {
    fn default() -> Self {
        Self { nv: 1e-8 }
    }
}

impl Denormal {
    fn ac(&mut self) -> f64 {
        self.nv = -self.nv;
        self.nv
    }
}

/// A filter with its own state per channel (Dsp::SimpleFilter).
#[derive(Debug, Clone)]
pub struct Filter {
    design: Design,
    channels: Vec<ChannelState>,
    denormal: Vec<Denormal>,
}

impl Filter {
    #[must_use]
    pub fn new(design: Design, channels: usize) -> Self {
        let n = design.stages.len();
        Self {
            design,
            channels: (0..channels)
                .map(|_| ChannelState {
                    v: vec![(0.0, 0.0); n],
                })
                .collect(),
            denormal: vec![Denormal::default(); channels],
        }
    }

    pub fn reset(&mut self) {
        for c in &mut self.channels {
            c.v.fill((0.0, 0.0));
        }
    }

    /// Filters one channel in place.
    pub fn process(&mut self, channel: usize, samples: &mut [f32]) {
        let Some(state) = self.channels.get_mut(channel) else {
            return;
        };
        let den = &mut self.denormal[channel];
        for s in samples.iter_mut() {
            let mut out = f64::from(*s);
            for (i, (stage, v)) in self.design.stages.iter().zip(state.v.iter_mut()).enumerate() {
                let vsa = if i == 0 { den.ac() } else { 0.0 };
                let w = out - stage.a1 * v.0 - stage.a2 * v.1 + vsa;
                let o = stage.b0 * w + stage.b1 * v.0 + stage.b2 * v.1;
                v.1 = v.0;
                v.0 = w;
                out = o;
            }
            *s = out as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain_at(design: &Design, freq: f64) -> f64 {
        Biquad::response(&design.stages, freq / 48000.0).abs()
    }

    #[test]
    fn low_pass_shape() {
        let d = Design::butterworth_low_pass(2, 48000.0, 1000.0);
        assert!((gain_at(&d, 10.0) - 1.0).abs() < 1e-3);
        assert!((gain_at(&d, 1000.0) - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-3);
        assert!(gain_at(&d, 8000.0) < 0.02);
        let d4 = Design::butterworth_low_pass(4, 48000.0, 100.0);
        assert!(gain_at(&d4, 1000.0) < 1e-3);
    }

    #[test]
    fn band_pass_shape() {
        for order in [1, 2] {
            let d = Design::butterworth_band_pass(order, 48000.0, 2000.0, 1000.0);
            let centre = gain_at(&d, (1500.0f64 * 2500.0).sqrt());
            assert!((centre - 1.0).abs() < 1e-2, "order {order}: {centre}");
            assert!(gain_at(&d, 100.0) < 0.2);
            assert!(gain_at(&d, 15000.0) < 0.2);
        }
    }

    #[test]
    fn filter_runs_stable() {
        let mut f = Filter::new(Design::butterworth_band_pass(2, 48000.0, 1850.0, 1550.0), 2);
        let mut x: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.3).sin()).collect();
        f.process(0, &mut x);
        assert!(x.iter().all(|s| s.is_finite() && s.abs() < 4.0));
    }
}
