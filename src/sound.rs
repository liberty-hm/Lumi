//! Волна на вкладке со звуком: слушает то, что играет движок, и раскладывает на полосы от низких к высоким.
//! Ни страницу, ни микрофон это не трогает, и никуда не записывается. Нужна Windows 10 версии 2004 или новее; на старых волны просто нет.
use std::{
    f32::consts::PI,
    mem::ManuallyDrop,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

use windows::{
    Win32::{
        Media::Audio::*,
        System::{
            Com::{BLOB, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize, StructuredStorage::*},
            Variant::VT_BLOB,
        },
    },
    core::{IUnknown, Interface, Ref, Result, implement},
};

pub const BANDS: usize = 12;
const RATE: u32 = 48_000;
/// Окно разбора, степень двойки: 2048 отсчётов — 43 мс
const WINDOW: usize = 2048;

pub struct Ear {
    off: Arc<AtomicBool>,
    from: Receiver<[f32; BANDS]>,
}

impl Ear {
    /// Слушает процесс `engine` и всех его потомков; `wake` зовут на каждый новый замер
    pub fn open(engine: u32, wake: impl Fn() + Send + 'static) -> Self {
        let (off, (tx, from)) = (Arc::new(AtomicBool::new(false)), channel());
        let stop = off.clone();
        std::thread::spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                let _done = listen(engine, &stop, &tx, &wake);
                #[cfg(debug_assertions)]
                eprintln!("звук: {_done:?}");
                CoUninitialize();
            }
        });
        Self { off, from }
    }
    /// Последний замер; пропущенные не нужны
    pub fn heard(&self) -> Option<[f32; BANDS]> {
        self.from.try_iter().last()
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.off.store(true, Ordering::Relaxed);
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

unsafe fn connect(engine: u32) -> Result<IAudioClient> {
    unsafe {
        let mut ask = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: engine, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE },
            },
        };
        // Память под просьбу наша, поэтому сам PROPVARIANT её не освобождает
        let mut wrap = ManuallyDrop::new(PROPVARIANT::default());
        let inner = &mut *wrap.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB { cbSize: size_of_val(&ask) as u32, pBlobData: (&raw mut ask).cast() };
        let (tx, rx) = channel();
        let done: IActivateAudioInterfaceCompletionHandler = Ready(tx).into();
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*wrap), &done)?;
        let _ = rx.recv_timeout(Duration::from_secs(5));
        let (mut code, mut client) = (Default::default(), None::<IUnknown>);
        op.GetActivateResult(&mut code, &mut client)?;
        code.ok()?;
        client.ok_or_else(windows::core::Error::empty)?.cast()
    }
}

unsafe fn listen(engine: u32, off: &AtomicBool, tx: &Sender<[f32; BANDS]>, wake: &dyn Fn()) -> Result<()> {
    unsafe {
        let client = connect(engine)?;
        let format = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, 2_000_000, 0, &format, None)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let (mut last, mut scale, mut quiet) = (vec![0f32; WINDOW], Scale::default(), false);
        while !off.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(33));
            let mut came = 0;
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    last.extend(std::iter::repeat_n(0., frames as usize));
                } else {
                    last.extend(std::slice::from_raw_parts(data.cast::<[f32; 2]>(), frames as usize).iter().map(|s| (s[0] + s[1]) / 2.));
                }
                capture.ReleaseBuffer(frames)?;
                came += frames as usize;
            }
            if came == 0 {
                last.extend([0f32; RATE as usize / 30]);
            }
            last.drain(..last.len() - WINDOW);
            let bands = scale.fit(&spectrum(&last));
            // Тишину достаточно сказать один раз
            let still = bands.iter().all(|b| *b == 0.);
            if !(still && quiet) {
                if tx.send(bands).is_err() {
                    break;
                }
                wake();
            }
            quiet = still;
        }
        client.Stop()
    }
}

/// Громкость полос в децибелах, от 45 Гц до 11 кГц
fn spectrum(samples: &[f32]) -> [f32; BANDS] {
    let n = samples.len();
    let bits = n.trailing_zeros();
    let (mut re, mut im) = (vec![0f32; n], vec![0f32; n]);
    for (i, s) in samples.iter().enumerate() {
        re[i.reverse_bits() >> (usize::BITS - bits)] = s * (0.5 - 0.5 * (2. * PI * i as f32 / n as f32).cos());
    }
    let mut half = 1;
    while half < n {
        for k in 0..half {
            let (sin, cos) = (-PI * k as f32 / half as f32).sin_cos();
            for a in (k..n).step_by(half * 2) {
                let b = a + half;
                let (x, y) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        half *= 2;
    }
    let edge = |i: usize| ((45. * (11_000f32 / 45.).powf(i as f32 / BANDS as f32)) * n as f32 / RATE as f32) as usize;
    std::array::from_fn(|i| {
        let from = edge(i).max(1);
        let to = edge(i + 1).max(from + 1);
        let most = (from..to).map(|k| re[k].hypot(im[k])).fold(0., f32::max) * 4. / n as f32;
        20. * most.max(1e-7).log10()
    })
}

/// Подгоняет под громкость: тихая и громкая музыка двигают волну одинаково
struct Scale([f32; BANDS]);
impl Default for Scale {
    fn default() -> Self {
        Self([-60.; BANDS])
    }
}
impl Scale {
    fn fit(&mut self, db: &[f32; BANDS]) -> [f32; BANDS] {
        let loudest = db.iter().copied().fold(f32::MIN, f32::max);
        std::array::from_fn(|i| {
            // Верхняя граница поднимается сразу, а опускается на 4 дБ в секунду
            let top = &mut self.0[i];
            *top = db[i].max(*top - 0.13).max(loudest - 45.).max(-75.);
            let v = ((db[i] - *top) / 30. + 1.).clamp(0., 1.);
            if loudest < -85. { 0. } else { (v * 100.).round() / 100. }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, loud: f32) -> Vec<f32> {
        (0..WINDOW).map(|i| loud * (2. * PI * hz * i as f32 / RATE as f32).sin()).collect()
    }

    #[test]
    fn bands() {
        let best = |hz| { let s = spectrum(&tone(hz, 0.5)); (0..BANDS).max_by(|a, b| s[*a].total_cmp(&s[*b])).unwrap() };
        assert_eq!(best(47.), 0);
        assert!(best(440.) > best(110.) && best(3000.) > best(440.) && best(10_000.) == BANDS - 1);
        // Громкость синуса известна: половина размаха — около −6 дБ
        let top = spectrum(&tone(1031.25, 0.5)).into_iter().fold(f32::MIN, f32::max);
        assert!((top + 6.).abs() < 1., "{top}");
    }

    #[test]
    fn loudness() {
        // Тихое и громкое дают одну волну, тишина — ровную воду
        let (mut a, mut b) = (Scale::default(), Scale::default());
        let (loud, quiet) = (a.fit(&spectrum(&tone(440., 0.8))), b.fit(&spectrum(&tone(440., 0.004))));
        assert!(loud.iter().zip(quiet).any(|(x, y)| *x > 0.9 && y > 0.9));
        assert_eq!(a.fit(&spectrum(&[0.; WINDOW])), [0.; BANDS]);
    }
}
