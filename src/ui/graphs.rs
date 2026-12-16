use super::*;
pub fn draw(c: &Canvas, app: &App) {
    let width = app.width - 242;
    let height = (app.height - 116) / 3;
    let half = (width - 14) / 2;
    let names = [
        "CPU",
        tr("Bellek", "Memory"),
        tr("Disk", "Disk"),
        tr("Ağ", "Network"),
        "GPU",
    ];
    for (i, name) in names.iter().enumerate() {
        let x = 222
            + if i == 0 {
                0
            } else {
                ((i - 1) % 2) as i32 * (half + 14)
            };
        let y = 82 + i.div_ceil(2) as i32 * (height + 12);
        let w = if i == 0 { width } else { half };
        let speed = i == 2 || i == 3;
        let rgb = [c.accent, 0x3984d8, 0x299971, 0xd7872f, 0x9b68da][i];
        c.fill([x, y, w, height], c.card, 10.);
        c.fill([x + 16, y + 17, 4, 16], rgb, 2.);
        c.label([x + 28, y, w - 180, 48], name, 2, c.ink);
        let value = app.graph.back().and_then(|s| s.values[i]).map(|v| {
            if speed {
                format!("{:.2} MB/s", v / 1e6)
            } else {
                format!("{v:.1} %")
            }
        });
        c.label(
            [x + w - 140, y, 130, 48],
            value.as_deref().unwrap_or(tr("Veri yok", "Unavailable")),
            2,
            c.ink,
        );
        let base = y + height - 14;
        let h = height - 62;
        for j in 0..=4 {
            c.fill([x + 16, base - h * j / 4, w - 32, 1], c.line, 0.);
        }
        let max = if speed {
            app.graph
                .iter()
                .filter_map(|s| s.values[i])
                .fold(1., f64::max)
        } else {
            100.
        };
        let mut last = None;
        if let Some(latest) = app.graph.back() {
            for s in &app.graph {
                let age = latest.at.duration_since(s.at).as_secs_f32();
                if age > 60. {
                    continue;
                }
                let p = s.values[i].map(|v| {
                    (
                        (x + w - 16) as f32 - age / 60. * (w - 32) as f32,
                        base as f32 - (v / max) as f32 * h as f32,
                    )
                });
                if let (Some(a), Some(b)) = (last, p) {
                    c.segment(a, b, rgb)
                }
                last = p;
            }
            if let Some((u, v)) = last {
                c.fill([u as i32 - 3, v as i32 - 3, 6, 6], rgb, 3.);
            }
        }
    }
}
