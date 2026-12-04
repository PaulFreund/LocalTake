//! Host diagnostics per participant (Paul, 04.12.): chosen devices, version,
//! coordinator round trip, send rate, and the reception in both directions.
//! Text only; the values come from the session snapshot.
use localtake_native_core::{
    Snapshot,
    diagnostics::{Diagnostics, Reception},
};
use uuid::Uuid;

fn rate(kbps: u64) -> String {
    if kbps >= 1000 {
        format!("{:.1} Mbit/s", kbps as f64 / 1000.0).replace('.', ",")
    } else {
        format!("{kbps} kbit/s")
    }
}
fn percent(value: f64) -> String {
    format!("{value:.1} %").replace('.', ",")
}
/// `skew`: receiver wall clock minus sender wall clock (ms), from both
/// participants' room-clock offsets. The picture delay is measured against
/// the sender's wall clock, so a machine running 300 ms off would otherwise
/// add or hide 300 ms.
fn reception(r: &Reception, skew: Option<f64>) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(kbps) = r.video_kbps {
        let mut video = format!("Bild {}", rate(kbps));
        if let Some(fps) = r.video_fps {
            video += &format!(" · {fps:.0} fps");
        }
        if let Some(loss) = r.video_loss {
            video += &format!(" · {} Verlust", percent(loss));
        }
        parts.push(video);
    }
    if let Some(ms) = r.delay_ms {
        match skew {
            Some(skew) => parts.push(format!(
                "Verzögerung {} ms",
                (ms as f64 - skew).max(0.0).round()
            )),
            // Without the sender's clock offset (browser, older client) the
            // raw value mixes in the two clocks' difference; browsers' RTCP
            // sender time is not even wall clock (seen: -13904 ms). Show it
            // only where it is plausible, marked as unchecked.
            None if (0..=3000).contains(&ms) => {
                parts.push(format!("Verzögerung ≈{ms} ms (Uhren nicht abgeglichen)"))
            }
            None => {}
        }
    }
    if let Some(kbps) = r.audio_kbps {
        let mut audio = format!("Ton {}", rate(kbps));
        if let Some(loss) = r.audio_loss {
            audio += &format!(" · {} Verlust", percent(loss));
        }
        parts.push(audio);
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}
fn devices(d: &Diagnostics) -> String {
    format!(
        "Mikro: {} · Kamera: {} · Ausgabe: {}",
        d.mic.as_deref().unwrap_or("aus"),
        d.camera.as_deref().unwrap_or("aus"),
        d.output.as_deref().unwrap_or("Standard"),
    )
}
fn link(d: &Diagnostics) -> String {
    let mut parts = Vec::new();
    if let Some(version) = &d.version {
        parts.push(version.clone());
    }
    if let Some(platform) = &d.platform {
        parts.push(platform.clone());
    }
    if let Some(rtt) = d.rtt_ms {
        parts.push(format!("Server-Ping {rtt:.0} ms"));
    }
    if let Some(kbps) = d.send_kbps {
        parts.push(format!("Bild-Senderate {}", rate(kbps)));
    }
    parts.join(" · ")
}

/// The diagnosis lines for one participant as the host sees them.
pub(crate) fn describe(state: &Snapshot, peer: Uuid) -> String {
    let Some(own) = state.participant_id else {
        return String::new();
    };
    if peer == own {
        let d = &state.diagnostics;
        return [devices(d), link(d)]
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    let mut lines = Vec::new();
    let report = state.peer_diagnostics.iter().find(|d| d.id == peer);
    // Host wall offset minus the peer's: "Bei dir" is received by the host.
    let skew = state
        .diagnostics
        .wall_offset_ms
        .zip(report.and_then(|r| r.diagnostics.wall_offset_ms))
        .map(|(host, peer)| host - peer);
    match report {
        Some(report) => {
            lines.push(devices(&report.diagnostics));
            let link = link(&report.diagnostics);
            if !link.is_empty() {
                lines.push(link);
            }
            if let Some(text) = report
                .diagnostics
                .peers
                .iter()
                .find(|r| r.id == own)
                .and_then(|r| reception(r, skew.map(|s| -s)))
            {
                lines.push(format!("Empfängt von dir: {text}"));
            }
        }
        None => lines.push("Keine Diagnose von diesem Teilnehmer (Browser oder ältere Version).".into()),
    }
    if let Some(text) = state
        .diagnostics
        .peers
        .iter()
        .find(|r| r.id == peer)
        .and_then(|r| reception(r, skew))
    {
        lines.push(format!("Bei dir: {text}"));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use localtake_native_core::diagnostics::PeerDiagnostics;
    #[test]
    fn host_sees_devices_link_and_both_directions() {
        let (own, guest) = (Uuid::new_v4(), Uuid::new_v4());
        let mut state = Snapshot {
            participant_id: Some(own),
            ..Snapshot::default()
        };
        state.diagnostics.mic = Some("Shure MV7".into());
        state.diagnostics.version = Some("v0.1.0 abc1234".into());
        // The host's wall clock runs 300 ms ahead of the guest's.
        state.diagnostics.wall_offset_ms = Some(300.0);
        state.diagnostics.peers.push(Reception {
            id: guest,
            video_kbps: Some(1760),
            video_fps: Some(29.6),
            video_loss: Some(0.4),
            audio_kbps: Some(64),
            audio_loss: Some(0.0),
            delay_ms: Some(385),
        });
        assert_eq!(
            describe(&state, own),
            "Mikro: Shure MV7 · Kamera: aus · Ausgabe: Standard\nv0.1.0 abc1234"
        );
        assert!(describe(&state, guest).starts_with("Keine Diagnose"));
        // Without the guest's clock offset: implausible raw delays are hidden.
        state.diagnostics.peers[0].delay_ms = Some(-13904);
        assert!(!describe(&state, guest).contains("Verzögerung"));
        state.diagnostics.peers[0].delay_ms = Some(120);
        assert!(describe(&state, guest).contains("Verzögerung ≈120 ms (Uhren nicht abgeglichen)"));
        state.diagnostics.peers[0].delay_ms = Some(385);
        state.peer_diagnostics.push(PeerDiagnostics {
            id: guest,
            diagnostics: Diagnostics {
                mic: Some("Headset".into()),
                camera: Some("C920".into()),
                platform: Some("Windows".into()),
                rtt_ms: Some(23.4),
                send_kbps: Some(400),
                wall_offset_ms: Some(0.0),
                peers: vec![Reception {
                    id: own,
                    video_kbps: Some(2000),
                    video_loss: Some(3.1),
                    delay_ms: Some(-280),
                    ..Reception::default()
                }],
                ..Diagnostics::default()
            },
            received: None,
        });
        assert_eq!(
            describe(&state, guest),
            "Mikro: Headset · Kamera: C920 · Ausgabe: Standard\n\
             Windows · Server-Ping 23 ms · Bild-Senderate 400 kbit/s\n\
             Empfängt von dir: Bild 2,0 Mbit/s · 3,1 % Verlust · Verzögerung 20 ms\n\
             Bei dir: Bild 1,8 Mbit/s · 30 fps · 0,4 % Verlust · Verzögerung 85 ms · Ton 64 kbit/s · 0,0 % Verlust"
        );
    }
}
