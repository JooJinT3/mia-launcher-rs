//! Sons de notificação: sinos sintetizados em WAV (PCM 16-bit) tocados via PlaySoundW.
//! `tocar_inicio` = dois sininhos ascendentes (~2s); `tocar_fim` = dois descendentes (~2s).
//! O timbre é de sino tubular: parciais inarmônicos com decaimento exponencial.

const TAXA: u32 = 22050;

/// Parciais de um sino tubular (razão, amplitude, tau de decaimento em s).
const PARCIAIS: &[(f32, f32, f32)] = &[
    (1.00, 1.00, 1.30),
    (2.00, 0.55, 0.90),
    (2.76, 0.45, 0.55),
    (4.07, 0.28, 0.38),
    (5.43, 0.18, 0.25),
];

/// Soma de sinos percutidos: cada nota é um "ding" com ataque instantâneo
/// e decaimento exponencial por parcial.
fn wav_sinos(notas: &[(f32, f32)], dur_total: f32) -> Vec<u8> {
    let n = (TAXA as f32 * dur_total) as usize;
    let dados = n * 2;
    let mut wav = Vec::with_capacity(44 + dados);

    // cabeçalho RIFF/WAVE PCM
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36u32 + dados as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // bloco fmt
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&TAXA.to_le_bytes());
    wav.extend_from_slice(&(TAXA * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(dados as u32).to_le_bytes());

    for i in 0..n {
        let t = i as f32 / TAXA as f32;
        let mut soma = 0.0f32;
        for &(freq, inicio) in notas {
            let dt = t - inicio;
            if dt < 0.0 {
                continue;
            }
            // ataque de ~3ms para evitar clique
            let env_atk = (dt / 0.003).min(1.0);
            for &(razao, amp, tau) in PARCIAIS {
                let fase = 2.0 * std::f32::consts::PI * freq * razao * dt;
                soma += amp * env_atk * (-dt / tau).exp() * fase.sin();
            }
        }
        let v = ((soma * 0.14).clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        wav.extend_from_slice(&v.to_le_bytes());
    }
    wav
}

fn tocar_bytes(wav: &'static [u8]) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        // SND_MEMORY exige que o buffer continue válido durante a reprodução → vaza (pequeno, ~90KB)
        unsafe {
            PlaySoundW(
                wav.as_ptr() as *const u16,
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = wav;
    }
}

fn som_inicio() -> &'static [u8] {
    static SOM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    // dois sininhos ascendentes: Mi4 → Si4 (ding-ding subindo, registro grave)
    // 2.8s para a cauda de decaimento do segundo sino tocar até o fim
    SOM.get_or_init(|| wav_sinos(&[(329.63, 0.0), (493.88, 0.85)], 4.0)).as_slice()
}

fn som_fim() -> &'static [u8] {
    static SOM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    // dois sininhos descendentes: Si4 → Mi4 (ding-dong descendo, registro grave)
    // 2.8s para a cauda de decaimento do segundo sino tocar até o fim
    SOM.get_or_init(|| wav_sinos(&[(493.88, 0.0), (329.63, 0.85)], 4.0)).as_slice()
}

/// Sininhos ascendentes (~2s) — início de download/envio.
pub fn tocar_inicio() {
    tocar_bytes(som_inicio());
}

/// Sininhos descendentes (~2s) — fim de download/envio.
pub fn tocar_fim() {
    tocar_bytes(som_fim());
}
