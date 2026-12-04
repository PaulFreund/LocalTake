//! One owned libopus encoder. No source, PCM resampling, file or network work.
use localtake_native_core::live_audio::{MAX_PACKET, SAMPLES};
use opusic_c::{
    Application, Bitrate, Channels, Encoder as Codec, ErrorCode, InbandFec, SampleRate,
};

pub(crate) const BITRATE: u32 = 48_000;
pub(crate) struct Encoder {
    codec: Codec,
}
impl Encoder {
    pub(crate) fn new() -> Result<Self, ErrorCode> {
        // Live only (originals are uncompressed): restricted low delay drops
        // the encoder lookahead from 6.5 ms to 2.5 ms (03./04.12.).
        let mut codec = Codec::new(Channels::Mono, SampleRate::Hz48000, Application::LowDelay)?;
        codec.set_bitrate(Bitrate::Value(BITRATE))?;
        codec.set_complexity(5)?;
        codec.set_vbr(true)?;
        codec.set_vbr_constraint(true)?;
        codec.set_dtx(false)?;
        codec.set_inband_fec(InbandFec::Off)?;
        Ok(Self { codec })
    }
    pub(crate) fn packet(&mut self, samples: &[f32]) -> Result<Vec<u8>, ErrorCode> {
        if samples.len() != SAMPLES || samples.iter().any(|v| !v.is_finite() || v.abs() > 1.) {
            return Err(ErrorCode::BadArg);
        }
        let mut output = [0; MAX_PACKET];
        let len = self.codec.encode_float_to_slice(samples, &mut output)?;
        let bytes = &output[..len];
        if opusic_c::utils::get_nb_samples(bytes, SampleRate::Hz48000)? != SAMPLES {
            return Err(ErrorCode::InvalidPacket);
        }
        Ok(bytes.to_vec())
    }
    #[cfg(test)]
    fn lookahead(&mut self) -> u32 {
        self.codec.get_look_ahead().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finite_twenty_ms_input_has_bounded_opus_packets_and_explicit_delay() {
        let mut encoder = Encoder::new().unwrap();
        assert_eq!(
            encoder.codec.get_bitrate().unwrap(),
            Bitrate::Value(BITRATE)
        );
        assert_eq!(encoder.codec.get_complexity().unwrap(), 5);
        assert!(encoder.codec.get_vbr().unwrap() && encoder.codec.get_vbr_constraint().unwrap());
        assert!(!encoder.codec.get_dtx().unwrap());
        // Restricted low delay: 2.5 ms (120 samples) at 48 kHz.
        assert!(encoder.lookahead() > 0 && encoder.lookahead() <= 120);
        assert_eq!(localtake_native_core::live_audio::RATE, 48_000);
        assert!(encoder.packet(&[0.; SAMPLES - 1]).is_err());
        assert!(encoder.packet(&[f32::NAN; SAMPLES]).is_err());
        assert!(encoder.packet(&[2.; SAMPLES]).is_err());
        for index in 0..50 {
            let samples: Vec<_> = (0..SAMPLES)
                .map(|n| {
                    (2. * std::f64::consts::PI * 660. * (index * SAMPLES + n) as f64 / 48_000.)
                        .sin() as f32
                        * 0.3
                })
                .collect();
            let packet = encoder.packet(&samples).unwrap();
            assert!(!packet.is_empty() && packet.len() <= MAX_PACKET);
            assert_eq!(
                opusic_c::utils::get_nb_samples(&packet, SampleRate::Hz48000).unwrap(),
                SAMPLES
            );
        }
    }
}
