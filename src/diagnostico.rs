//! Diagnóstico de la aplicación: log propio y watchdog de frames.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Log de diagnóstico (%APPDATA%/ascua/logs/engine.log).
pub fn log(msg: &str) {
    crate::registro::log_to("engine.log", msg);
}

// ---- Watchdog de frames (diagnóstico de congelamientos) ----
// La UI marca en qué fase del frame está; un hilo aparte avisa en el log si
// el frame lleva >5 s sin terminar, con la fase y la profundidad de reentrada.

/// Fase actual del frame de la UI (0 = entre frames). Tabla en main.rs.
pub static FRAME_PHASE: AtomicUsize = AtomicUsize::new(0);
/// Frames anidados en curso (>1 = reentrada desde un bombeo de mensajes).
pub static FRAME_DEPTH: AtomicUsize = AtomicUsize::new(0);
static LAST_FRAME_END_MS: AtomicU64 = AtomicU64::new(0);

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn phase(p: usize) {
    FRAME_PHASE.store(p, Ordering::Relaxed);
}

/// Marca el fin de un frame completo.
pub fn frame_done() {
    LAST_FRAME_END_MS.store(now_ms(), Ordering::Relaxed);
    FRAME_PHASE.store(0, Ordering::Relaxed);
}

/// Arranca el hilo watchdog (una vez). Loguea un STALL como mucho cada 10 s.
pub fn start_watchdog() {
    std::thread::Builder::new()
        .name("ascua-watchdog".into())
        .spawn(|| {
            let mut last_report = 0u64;
            loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                let last = LAST_FRAME_END_MS.load(Ordering::Relaxed);
                let phase = FRAME_PHASE.load(Ordering::Relaxed);
                if last == 0 || phase == 0 {
                    continue;
                }
                let stalled = now_ms().saturating_sub(last);
                if stalled > 5000 && now_ms().saturating_sub(last_report) > 10_000 {
                    last_report = now_ms();
                    log(&format!(
                        "STALL: frame sin terminar desde hace {stalled} ms, fase={phase}, profundidad={}",
                        FRAME_DEPTH.load(Ordering::Relaxed)
                    ));
                }
            }
        })
        .ok();
}
