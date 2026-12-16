use std::{env, fs, path::PathBuf, process::Command};
fn pixel(x: f64, y: f64) -> [u8; 4] {
    let outline = [
        (49., 2.),
        (64., 16.),
        (72., 30.),
        (73., 42.),
        (82., 33.),
        (89., 51.),
        (90., 66.),
        (85., 80.),
        (74., 91.),
        (60., 97.),
        (40., 97.),
        (26., 91.),
        (15., 79.),
        (10., 64.),
        (12., 51.),
        (20., 35.),
        (24., 48.),
        (31., 39.),
        (39., 30.),
        (46., 17.),
        (49., 2.),
    ];
    let inside = outline
        .windows(2)
        .filter(|pair| {
            let [(a, b), (c, d)] = [pair[0], pair[1]];
            (b > y) != (d > y) && x < a + (c - a) * (y - b) / (d - b)
        })
        .count()
        % 2
        == 1;
    if !inside {
        return [0; 4];
    }
    let line = [
        (13., 65.),
        (32., 65.),
        (43., 45.),
        (54., 79.),
        (64., 57.),
        (72., 65.),
        (88., 65.),
    ];
    for pair in line.windows(2) {
        let [(a, b), (c, d)] = [pair[0], pair[1]];
        let (u, v) = (c - a, d - b);
        let t = (((x - a) * u + (y - b) * v) / (u * u + v * v)).clamp(0., 1.);
        if (x - a - t * u).hypot(y - b - t * v) < 3.4 {
            return [255; 4];
        }
    }
    [55, (92. - y * 0.75) as u8, (255. - y * 0.54) as u8, 255]
}
fn icon() -> Vec<u8> {
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut data = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for n in sizes {
        let offset = 6 + 16 * sizes.len() + images.len();
        let size = 40 + n * n * 4 + n * n.div_ceil(32) * 4;
        data.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        data.extend(size.to_le_bytes());
        data.extend((offset as u32).to_le_bytes());
        for v in [40, n, n * 2, 0x200001, 0, n * n * 4, 0, 0, 0, 0] {
            images.extend(v.to_le_bytes());
        }
        for y in (0..n).rev() {
            for x in 0..n {
                let mut sum = [0u32; 4];
                for j in 0..4 {
                    for i in 0..4 {
                        let f = |k| (k as f64 + 0.5) * 25. / n as f64;
                        for (s, b) in sum.iter_mut().zip(pixel(f(4 * x + i), f(4 * y + j))) {
                            *s += u32::from(b)
                        }
                    }
                }
                let hits = (sum[3] / 255).max(1);
                images.extend(sum[..3].iter().map(|v| (v / hits) as u8));
                images.push((sum[3] / 16) as u8);
            }
        }
        images.resize(images.len() + (n * n.div_ceil(32) * 4) as usize, 0);
    }
    data.extend(images);
    data
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("shanami.ico"), icon()).unwrap();
    fs::write(
        out.join("shanami.rc"),
        r#"1 ICON "shanami.ico"
1 VERSIONINFO
FILEVERSION 0,1,0,0
PRODUCTVERSION 0,1,0,0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Shanami Task Manager"
   VALUE "FileVersion", "0.1.0"
   VALUE "ProductName", "Shanami Task Manager"
   VALUE "ProductVersion", "0.1.0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END"#,
    )
    .unwrap();
    let bin = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join(r"Windows Kits\10\bin");
    let rc = fs::read_dir(bin)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join(r"x64\rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| PathBuf::from("rc.exe"));
    let status = Command::new(rc)
        .current_dir(&out)
        .args(["/nologo", "shanami.rc"])
        .status()
        .expect("Windows SDK resource compiler");
    assert!(status.success());
    for arg in [
        out.join("shanami.res").display().to_string(),
        "/MANIFEST:EMBED".into(),
        "/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='amd64' publicKeyToken='6595b64144ccf1df' language='*'".into(),
        "/MANIFESTUAC:level='asInvoker' uiAccess='false'".into(),
    ] {
        println!("cargo:rustc-link-arg-bin=shanami-task-manager={arg}");
    }
}
