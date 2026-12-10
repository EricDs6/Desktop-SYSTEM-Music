use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct AudioPlayer {
    _stream: Option<OutputStream>,
    stream_handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
    volume: f32,
    is_playing: bool,
    is_paused: bool,
    current_path: Option<PathBuf>,
    duration_secs: f64,
    base_offset_secs: f64,
    play_started_at: Option<Instant>,
}

impl AudioPlayer {
    pub fn new(initial_volume: u8) -> Self {
        let vol = (initial_volume.min(100) as f32) / 100.0;
        let (stream, handle) = match OutputStream::try_default() {
            Ok((s, h)) => (Some(s), Some(h)),
            Err(_) => (None, None),
        };
        Self {
            _stream: stream,
            stream_handle: handle,
            sink: None,
            volume: vol,
            is_playing: false,
            is_paused: false,
            current_path: None,
            duration_secs: 0.0,
            base_offset_secs: 0.0,
            play_started_at: None,
        }
    }

    fn ensure_stream(&mut self) -> Result<&OutputStreamHandle, String> {
        if self.stream_handle.is_none() {
            let (s, h) = OutputStream::try_default()
                .map_err(|e| format!("Falha ao inicializar áudio: {}", e))?;
            self._stream = Some(s);
            self.stream_handle = Some(h);
        }
        self.stream_handle
            .as_ref()
            .ok_or_else(|| "Dispositivo de áudio indisponível".to_string())
    }

    /// Play a file that was already validated by [`prepare_playable`].
    /// This never spawns ffmpeg, so it is safe to call from the UI thread.
    pub fn play_file(&mut self, path: &Path, start_seconds: f64) -> Result<f64, String> {
        self.stop();

        let playable_path = cached_wav_sibling(path).unwrap_or_else(|| path.to_path_buf());
        let decoder = open_decoder(&playable_path)?;
        let detected_dur = decoder
            .total_duration()
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);

        let handle = self.ensure_stream()?;
        let sink = Sink::try_new(handle)
            .map_err(|e| format!("Erro ao criar player de áudio: {}", e))?;
        sink.set_volume(self.volume);
        sink.append(decoder);

        let start = start_seconds.max(0.0);
        if start > 0.0 {
            let _ = sink.try_seek(Duration::from_secs_f64(start));
        }

        sink.play();
        self.sink = Some(sink);
        self.current_path = Some(playable_path);
        self.duration_secs = detected_dur;
        self.base_offset_secs = start;
        self.play_started_at = Some(Instant::now());
        self.is_playing = true;
        self.is_paused = false;

        Ok(detected_dur)
    }

    pub fn toggle_pause(&mut self) {
        if !self.is_playing {
            return;
        }
        if self.is_paused {
            self.resume();
        } else {
            self.pause();
        }
    }

    pub fn pause(&mut self) {
        if let Some(sink) = &self.sink {
            if !self.is_paused {
                self.base_offset_secs = self.position_seconds();
                self.play_started_at = None;
                sink.pause();
                self.is_paused = true;
            }
        }
    }

    pub fn resume(&mut self) {
        if let Some(sink) = &self.sink {
            if self.is_paused {
                sink.play();
                self.play_started_at = Some(Instant::now());
                self.is_paused = false;
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
        self.is_playing = false;
        self.is_paused = false;
        self.base_offset_secs = 0.0;
        self.play_started_at = None;
    }

    pub fn seek(&mut self, seconds: f64) -> bool {
        let mut target = seconds.max(0.0);
        if self.duration_secs > 1.0 {
            target = target.min(self.duration_secs - 0.5);
        }
        if let Some(sink) = &self.sink {
            if sink.try_seek(Duration::from_secs_f64(target)).is_ok() {
                self.base_offset_secs = target;
                if !self.is_paused {
                    self.play_started_at = Some(Instant::now());
                }
                return true;
            }
        }
        false
    }

    pub fn set_volume(&mut self, volume: u8) {
        self.volume = (volume.min(100) as f32) / 100.0;
        if let Some(sink) = &self.sink {
            sink.set_volume(self.volume);
        }
    }

    pub fn position_seconds(&self) -> f64 {
        if !self.is_playing {
            return 0.0;
        }
        if let Some(sink) = &self.sink {
            let pos = sink.get_pos().as_secs_f64();
            if pos > 0.0 || self.is_paused {
                return pos;
            }
        }
        if self.is_paused {
            self.base_offset_secs
        } else if let Some(started) = self.play_started_at {
            self.base_offset_secs + started.elapsed().as_secs_f64()
        } else {
            self.base_offset_secs
        }
    }

    pub fn duration_seconds(&self) -> f64 {
        self.duration_secs
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing && !self.is_paused
    }

    pub fn is_active(&self) -> bool {
        self.is_playing
    }

    pub fn is_finished(&mut self) -> bool {
        if !self.is_playing || self.is_paused {
            return false;
        }
        if let Some(sink) = &self.sink {
            if sink.empty() {
                self.is_playing = false;
                self.play_started_at = None;
                return true;
            }
        }
        false
    }
}

/// Make sure `path` can be decoded by rodio; otherwise transcode it to WAV with ffmpeg.
/// May block for several seconds, so call it from a worker thread.
pub fn prepare_playable(path: &Path, ffmpeg: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(wav) = cached_wav_sibling(path) {
        return Ok(wav);
    }
    match open_decoder(path) {
        Ok(_) => Ok(path.to_path_buf()),
        Err(first_err) => match ffmpeg {
            Some(ff) => transcode_to_wav(path, ff)
                .ok_or_else(|| format!("Formato não suportado ({})", first_err)),
            None => Err(format!("Formato não suportado ({})", first_err)),
        },
    }
}

fn open_decoder(path: &Path) -> Result<Decoder<BufReader<File>>, String> {
    let file = File::open(path).map_err(|e| format!("Erro ao abrir arquivo: {}", e))?;
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Decoder::new(BufReader::new(file))
    }));
    match res {
        Ok(Ok(dec)) => Ok(dec),
        Ok(Err(e)) => Err(format!("Erro ao decodificar áudio: {}", e)),
        Err(_) => Err("Decoder panic (contêiner incompatível)".to_string()),
    }
}

fn cached_wav_sibling(src: &Path) -> Option<PathBuf> {
    let stem = src.file_stem()?.to_string_lossy();
    let parent = src.parent()?;
    let out = parent.join(format!("{}._rodio.wav", stem));
    if out.is_file() && std::fs::metadata(&out).map(|m| m.len() > 10_000).unwrap_or(false) {
        Some(out)
    } else {
        None
    }
}

fn transcode_to_wav(src: &Path, ffmpeg: &Path) -> Option<PathBuf> {
    let stem = src.file_stem()?.to_string_lossy();
    let parent = src.parent()?;
    let out = parent.join(format!("{}._rodio.wav", stem));
    if out.is_file() && std::fs::metadata(&out).map(|m| m.len() > 10_000).unwrap_or(false) {
        return Some(out);
    }
    let tmp = parent.join(format!("{}._rodio.wav.part", stem));
    let mut cmd = Command::new(ffmpeg);
    cmd.args([
        "-y",
        "-v",
        "error",
        "-i",
    ])
    .arg(src)
    .args([
        "-vn",
        "-acodec",
        "pcm_s16le",
        "-ar",
        "44100",
        "-ac",
        "2",
        "-f",
        "wav",
    ])
    .arg(&tmp);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
    if ok && tmp.is_file() {
        let _ = std::fs::rename(&tmp, &out);
        if out.is_file() {
            return Some(out);
        }
    }
    let _ = std::fs::remove_file(&tmp);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn test_play_cached_m4a() {
        let p = PathBuf::from(r"C:\Users\Eric\AppData\Local\Temp\spotify_player_cache\Baco Exu do Blues - Me Desculpa Jay Z (feat. 1LUM3) [N9gRDSBPhLo].m4a");
        assert!(p.exists());
        let yt = crate::youtube_client::YouTubeClient::new();
        let mut player = AudioPlayer::new(70);
        let playable = prepare_playable(&p, yt.ffmpeg_path().map(|f| f.as_path())).unwrap();
        let res = player.play_file(&playable, 0.0);
        println!("play_file result: {:?}", res);
        assert!(res.is_ok());
        let seek_ok = player.seek(45.0);
        println!("seek(45.0) = {}, pos = {}", seek_ok, player.position_seconds());
        assert!(seek_ok);
    }
}
