//! Synthetic-only: which H.264 profile/level the real Windows live encoders
//! write for given live sizes. No device, file, profile or network.
#[path = "../src/video_encoder.rs"]
#[allow(dead_code)]
mod video_encoder;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    {
        use video_encoder::{Settings, windows::Encoder};
        let sizes = [
            ("camera", 640, 360, 750_000, false),
            ("camera", 1280, 720, 2_000_000, false),
            ("camera", 1920, 1080, 4_000_000, false),
            ("screen", 1280, 720, 2_500_000, true),
            ("screen", 1920, 1080, 2_500_000, true),
            ("screen", 2560, 1440, 6_000_000, true),
            ("screen", 3840, 2160, 10_000_000, true),
        ];
        for (kind, width, height, bitrate, screen) in sizes {
            let settings = Settings {
                width,
                height,
                rate_num: 15,
                rate_den: 1,
                bitrate,
            };
            let result = std::thread::spawn(move || -> Result<Vec<u8>, String> {
                let mut encoder = if screen {
                    Encoder::new_screen_live_srgb(settings)
                } else {
                    Encoder::new(settings)
                }
                .map_err(|e| e.to_string())?;
                encoder.prime().map_err(|e| e.to_string())?;
                Ok(encoder.description().to_vec())
            })
            .join()
            .map_err(|_| "encoder thread panicked")?;
            match result {
                Ok(avcc) if avcc.len() >= 4 => println!(
                    "{kind} {width}x{height}: profile {} compat 0x{:02x} level {}",
                    avcc[1], avcc[2], avcc[3]
                ),
                Ok(avcc) => println!("{kind} {width}x{height}: short avcC {avcc:?}"),
                Err(e) => println!("{kind} {width}x{height}: error {e}"),
            }
        }
        // Live bitrate changes while encoding: synthetic noise, 15 fps,
        // 6 s per step. Prints the measured output rate of each step.
        let rates = std::thread::spawn(|| -> Result<Vec<(u32, f64)>, String> {
            use video_encoder::Time;
            let settings = Settings {
                width: 640,
                height: 360,
                rate_num: 15,
                rate_den: 1,
                bitrate: 750_000,
            };
            let mut encoder = Encoder::new(settings).map_err(|e| e.to_string())?;
            encoder.prime().map_err(|e| e.to_string())?;
            let mut bytes = vec![128u8; settings.frame_bytes().map_err(|e| e.to_string())?];
            let luma = 640 * 360;
            let mut seed = 0x1234_5678u32;
            let mut at = 1_000_000u64;
            let mut out = Vec::new();
            for target in [750_000u32, 200_000, 1_500_000, 400_000] {
                encoder.set_bitrate(target).map_err(|e| e.to_string())?;
                let mut sent = 0usize;
                for _ in 0..90 {
                    for b in &mut bytes[..luma] {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        *b = 16 + (seed >> 24) as u8 % 220;
                    }
                    encoder
                        .push(
                            &bytes,
                            Time {
                                timestamp_us: at,
                                duration_us: 66_667,
                            },
                            &mut |p| {
                                sent += p.bytes.len();
                                Ok(())
                            },
                        )
                        .map_err(|e| e.to_string())?;
                    at += 66_667;
                }
                out.push((target, sent as f64 * 8.0 / 6.0));
            }
            Ok(out)
        })
        .join()
        .map_err(|_| "encoder thread panicked")?;
        match rates {
            Ok(rates) => {
                for (target, measured) in rates {
                    println!(
                        "live bitrate target {target} -> measured {:.0} ({:.0}%)",
                        measured,
                        measured * 100.0 / f64::from(target)
                    );
                }
            }
            Err(e) => println!("live bitrate: error {e}"),
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Windows encoder adapter unavailable".into())
    }
}
