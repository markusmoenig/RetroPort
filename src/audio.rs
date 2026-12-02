use std::sync::Arc;

use anyhow::{Context, Result, bail};
use cpal::{
    FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use retroport_emulation::AudioQueue;

pub struct Audio {
    pub sample_rate: u32,
    pub queue: Arc<AudioQueue>,
    stream: cpal::Stream,
}

impl Audio {
    pub fn open() -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("No audio output device")?;
        let supported = device.default_output_config()?;
        let config = supported.config();
        let sample_rate = config.sample_rate;
        anyhow::ensure!(
            (8_001..1_048_576).contains(&sample_rate),
            "Unsupported audio output rate {sample_rate} Hz"
        );
        let queue = Arc::new(AudioQueue::new((sample_rate / 8) as usize));
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build_stream::<f32>(&device, &config, &queue)?,
            SampleFormat::I16 => build_stream::<i16>(&device, &config, &queue)?,
            SampleFormat::U16 => build_stream::<u16>(&device, &config, &queue)?,
            format => bail!("Unsupported audio output format {format:?}"),
        };
        Ok(Self {
            sample_rate,
            queue,
            stream,
        })
    }

    pub fn start(&self) -> Result<()> {
        self.stream.play().context("Start audio output")
    }
}

fn build_stream<S: SizedSample + FromSample<i16>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    queue: &Arc<AudioQueue>,
) -> Result<cpal::Stream> {
    let channels = usize::from(config.channels);
    anyhow::ensure!(channels > 0, "Audio output has no channels");
    let queue = Arc::clone(queue);
    let stream = device.build_output_stream(
        config,
        move |output: &mut [S], _| {
            for frame in output.chunks_exact_mut(channels) {
                let [left, right] = queue.pop().unwrap_or([0, 0]);
                if let [mono] = frame {
                    let mixed = (i32::from(left) + i32::from(right)) / 2;
                    *mono = S::from_sample(mixed as i16);
                } else {
                    frame[0] = S::from_sample(left);
                    frame[1] = S::from_sample(right);
                    frame[2..].fill(S::from_sample(0));
                }
            }
        },
        |error| eprintln!("Audio output: {error}"),
        None,
    )?;
    Ok(stream)
}
