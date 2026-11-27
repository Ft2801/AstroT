//! Writes the transforms of `local/tmp/fft/in_*.bin` for the comparison with numpy (local check).
use astrot_ops::pocketfft::{C32, C64, Cfftp, numpy_fft2};

#[test]
#[ignore]
fn dump() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/fft");
    for e in std::fs::read_dir(&dir).expect("the folder") {
        let p = e.expect("entry").path();
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        let Some(rest) = name.strip_prefix("in_").and_then(|s| s.strip_suffix(".bin")) else { continue };
        let dims: Vec<usize> = rest.split('x').map(|s| s.parse().expect("size")).collect();
        let raw = std::fs::read(&p).expect("data");
        let f: Vec<f32> = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let mut c: Vec<C32> = f.chunks_exact(2).map(|v| C32::new(v[0], v[1])).collect();
        if dims.len() == 1 {
            let mut d: Vec<C64> = c.iter().map(|v| C64::new(f64::from(v.r), f64::from(v.i))).collect();
            Cfftp::<f64>::new(dims[0]).exec(&mut d, 1.0, true);
            c = d.iter().map(|v| C32::new(v.r as f32, v.i as f32)).collect();
        } else {
            numpy_fft2(&mut c, dims[1], dims[0], true);
        }
        let out: Vec<u8> = c.iter().flat_map(|v| [v.r.to_le_bytes(), v.i.to_le_bytes()]).flatten().collect();
        std::fs::write(dir.join(format!("out_{rest}.bin")), out).expect("write");
    }
}

/// The kernels of Diffraction Spikes for the comparison with the reference (local check).
#[test]
#[ignore]
fn psf_dump() {
    use astrot_ops::pupil_psf::{PupilSpec, circular_pupil, segmented_pupil, simulate_psf};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/fft");
    let circ = circular_pupil(&PupilSpec::default());
    let seg = segmented_pupil(0.0);
    for (name, p) in [("circ", &circ), ("seg", &seg)] {
        let bytes: Vec<u8> = p.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("pupil_{name}.bin")), bytes).expect("write");
        for s in [1.15, 1.0, 0.85] {
            let (k, n) = simulate_psf(p, 1024, s, 2.0);
            let bytes: Vec<u8> = k.iter().flat_map(|v| v.to_le_bytes()).collect();
            std::fs::write(dir.join(format!("psf_{name}_{s}_{n}.bin")), bytes).expect("write");
        }
    }
}

/// The steps of the kernel of the segmented pupil (local check).
#[test]
#[ignore]
fn psf_steps() {
    use astrot_ops::pocketfft::{C32, numpy_fft2};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/fft");
    let p = astrot_ops::pupil_psf::segmented_pupil(0.0);
    let n = 1024;
    let mut c: Vec<C32> = vec![C32::default(); n * n];
    for y in 0..n {
        for x in 0..n {
            c[y * n + x] = C32::new(p[((y + n / 2) % n) * n + (x + n / 2) % n], 0.0);
        }
    }
    numpy_fft2(&mut c, n, n, true);
    let mut i: Vec<f32> = c.iter().map(|v| { let m = astrot_cv::npmath::cabsf(v.r, v.i); m * m }).collect();
    let mx = i.iter().copied().fold(0.0f32, f32::max) + 1e-8;
    i.iter_mut().for_each(|v| *v /= mx);
    let mut b = vec![0.0f32; n * n];
    astrot_cv::smooth::gaussian_blur_32f_ksize(&i, &mut b, n, n, 13, 2.0);
    for (name, v) in [("int", &i), ("blur", &b)] {
        let bytes: Vec<u8> = v.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("step_{name}.bin")), bytes).expect("write");
    }
}

/// `f32::hypot` over the pairs of `hyp_in.bin` (local check).
#[test]
#[ignore]
fn hypot_dump() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/fft");
    let raw = std::fs::read(dir.join("hyp_in.bin")).expect("data");
    let f: Vec<f32> = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let out: Vec<u8> = f.chunks_exact(2).flat_map(|v| v[0].hypot(v[1]).to_le_bytes()).collect();
    std::fs::write(dir.join("hyp_out.bin"), out).expect("write");
}

/// The single precision transforms of `local/tmp/fft/f32/in_*.bin` (local check).
#[test]
#[ignore]
fn f32_dump() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/fft/f32b");
    for e in std::fs::read_dir(&dir).expect("the folder") {
        let p = e.expect("entry").path();
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        let Some(n) = name.strip_prefix("in_").and_then(|s| s.strip_suffix(".bin")) else { continue };
        let raw = std::fs::read(&p).expect("data");
        let f: Vec<f32> = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let mut c: Vec<C32> = f.chunks_exact(2).map(|v| C32::new(v[0], v[1])).collect();
        Cfftp::<f32>::new(n.parse().expect("n")).exec(&mut c, 1.0, true);
        let out: Vec<u8> = c.iter().flat_map(|v| [v.r.to_le_bytes(), v.i.to_le_bytes()]).flatten().collect();
        std::fs::write(dir.join(format!("out_{n}.bin")), out).expect("write");
    }
}

/// `scipy.fft.rfftn` / `irfftn` of the planes of `local/tmp/fft/r2/` (local check).
#[test]
#[ignore]
fn r2_dump() {
    use astrot_ops::pocketfft::{scipy_irfft2, scipy_rfft2};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/fft/r2");
    let read = |p: &std::path::Path| -> Vec<f32> {
        std::fs::read(p).expect("data").chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
    };
    for e in std::fs::read_dir(&dir).expect("the folder") {
        let p = e.expect("entry").path();
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        let Some(rest) = name.strip_prefix("x_").and_then(|s| s.strip_suffix(".bin")) else { continue };
        let d: Vec<usize> = rest.split('x').map(|s| s.parse().expect("size")).collect();
        let (h, w) = (d[0], d[1]);
        let x = read(&p);
        let f = scipy_rfft2(&x, w, h).expect("supported");
        let bytes: Vec<u8> = f.iter().flat_map(|v| [v.r.to_le_bytes(), v.i.to_le_bytes()]).flatten().collect();
        std::fs::write(dir.join(format!("f_{rest}.bin")), bytes).expect("write");
        let spec: Vec<C32> = read(&dir.join(format!("s_{rest}.bin"))).chunks_exact(2).map(|v| C32::new(v[0], v[1])).collect();
        let b = scipy_irfft2(&spec, w, h).expect("supported");
        let bytes: Vec<u8> = b.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("b_{rest}.bin")), bytes).expect("write");
    }
}

/// `boxer` of the drizzle on the quads of `local/tmp/drz/quads.bin` (local check).
#[test]
#[ignore]
fn boxer_dump() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/drz");
    let raw = std::fs::read(dir.join("quads.bin")).expect("data");
    let f: Vec<f32> = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let out: Vec<u8> = f
        .chunks_exact(10)
        .flat_map(|q| {
            let x = [q[2], q[3], q[4], q[5]];
            let y = [q[6], q[7], q[8], q[9]];
            astrot_ops::drizzle::boxer_check(q[0], q[1], &x, &y).to_le_bytes()
        })
        .collect();
    std::fs::write(dir.join("boxer_rust.bin"), out).expect("write");
}

/// The drizzle pixel maps of the homographies of `local/tmp/drz/h_*.bin` (local check).
#[test]
#[ignore]
fn pixmap_dump() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/drz");
    for e in std::fs::read_dir(&dir).expect("the folder") {
        let p = e.expect("entry").path();
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        let Some(tag) = name.strip_prefix("h_").and_then(|s| s.strip_suffix(".bin")) else { continue };
        let raw = std::fs::read(&p).expect("data");
        let h: Vec<f64> = raw.chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect();
        let hh: [f64; 9] = h[..9].try_into().unwrap();
        let m = astrot_ops::drizzle::map_image_coordinates_h(1200, 1000, &hh, 2400, 2000, 2.0);
        let out: Vec<u8> = m.xmap.iter().chain(m.ymap.iter()).flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("map_{tag}.bin")), out).expect("write");
    }
}

/// `prepare_h` of the homographies of `local/tmp/drz/h_*.bin` (local check).
#[test]
#[ignore]
fn prepare_dump() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/drz");
    for e in std::fs::read_dir(&dir).expect("the folder") {
        let p = e.expect("entry").path();
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        let Some(tag) = name.strip_prefix("h_").and_then(|s| s.strip_suffix(".bin")) else { continue };
        let raw = std::fs::read(&p).expect("data");
        let h: Vec<f64> = raw.chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect();
        let hh: [f64; 9] = h[..9].try_into().unwrap();
        let hp = astrot_ops::drizzle::prepare_h(&hh, 2.0, 1000, 2000);
        let out: Vec<u8> = hp.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("prep_{tag}.bin")), out).expect("write");
    }
}

/// The deconvolutions of `local/tmp/dec/case.json` for the comparison with the reference's
/// exported entry points (local check; needs `ASTROT_FFTW_DIR`).
#[test]
#[ignore]
fn deconv_dump() {
    use astrot_ops::deconvolution::{IterativeOptions, RegType, rl_plane, sb_plane, wiener_plane_threads};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/dec");
    let read = |n: &str| -> Vec<f32> {
        std::fs::read(dir.join(n)).expect("data").chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
    };
    let spec = std::fs::read_to_string(dir.join("case.txt")).expect("case");
    let v: Vec<&str> = spec.split_whitespace().collect();
    let (w, h, ks, what) = (v[0].parse().expect("w"), v[1].parse().expect("h"), v[2].parse().expect("ks"), v[3]);
    let alpha: f64 = v[4].parse().expect("alpha");
    let iters: usize = v[5].parse().expect("iters");
    let img = read("img.bin");
    let k = read("k.bin");
    let regtype = match v.get(6).copied().unwrap_or("nonegrad") {
        "nonemult" => RegType::NoneMult,
        "tvmult" => RegType::TvMult,
        "fhmult" => RegType::FhMult,
        "tvgrad" => RegType::TvGrad,
        "fhgrad" => RegType::FhGrad,
        _ => RegType::NoneGrad,
    };
    let opt = IterativeOptions { alpha, max_iter: iters, regtype, stepsize: 0.01, threads: 12, ..IterativeOptions::default() };
    let out = match what {
        "wiener" => wiener_plane_threads(&img, w, h, &k, ks, 1.0f32 / (alpha as f32), 12).expect("wiener"),
        "sb" => sb_plane(&img, w, h, &k, ks, &opt).expect("sb"),
        _ => rl_plane(&img, w, h, &k, ks, &opt).expect("rl"),
    };
    let bytes: Vec<u8> = out.iter().flat_map(|x| x.to_le_bytes()).collect();
    std::fs::write(dir.join("rust.bin"), bytes).expect("write");
}

/// One stage of the deconvolution on `local/tmp/dec/stage.txt` (local check).
#[test]
#[ignore]
fn stage_dump() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/tmp/dec");
    let read = |n: &str| -> Vec<f32> {
        std::fs::read(dir.join(n)).expect("data").chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
    };
    let spec = std::fs::read_to_string(dir.join("stage.txt")).expect("spec");
    let v: Vec<&str> = spec.split_whitespace().collect();
    let (w, h, ks, stage): (usize, usize, usize, u32) = (v[0].parse().expect("w"), v[1].parse().expect("h"), v[2].parse().expect("ks"), v[3].parse().expect("stage"));
    let sigma: f32 = v[4].parse().expect("sigma");
    let mut x = read("img.bin");
    let k = read("k.bin");
    if stage == 10 {
        use astrot_ops::fftwf::{AlignedBuf, C32, Dir, Planning, Session, many_2d};
        let _s = Session::begin(12);
        let mut b = AlignedBuf::zeroed(w * h);
        for (c, &v) in b.iter_mut().zip(&x) {
            *c = C32::new(v, 0.0);
        }
        many_2d(&mut b, h, w, 1, Dir::Forward, Planning::WisdomOrMeasure);
        let bytes: Vec<u8> = b.iter().flat_map(|c| [c.re.to_le_bytes(), c.im.to_le_bytes()]).flatten().collect();
        std::fs::write(dir.join("rust.bin"), bytes).expect("write");
        return;
    }
    astrot_ops::deconvolution::stage_check(&mut x, w, h, &k, ks, sigma, stage, 12);
    let bytes: Vec<u8> = x.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(dir.join("rust.bin"), bytes).expect("write");
}
