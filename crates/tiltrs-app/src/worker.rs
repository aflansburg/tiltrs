//! Loader and saver threads. `tiltrs_core::load` and `tiltrs_core::save` run
//! only here.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use eframe::egui;
use tiltrs_core::{EditParams, LoadedImage, Preview, SaveMode, SaveOutcome};

/// Ask the loader for one image.
pub struct LoadRequest {
    pub generation: u64,
    pub path: PathBuf,
    /// Longest edge of the preview, in pixels.
    pub max_edge: u32,
}

/// The loader's answer.
pub struct LoadResult {
    pub generation: u64,
    pub result: Result<(Arc<LoadedImage>, Preview), String>,
}

/// Ask the saver to write one file.
pub struct SaveRequest {
    pub image: Arc<LoadedImage>,
    pub params: EditParams,
    pub mode: SaveMode,
}

/// The saver's answer.
pub struct SaveResult {
    /// The source file.
    pub path: PathBuf,
    pub mode: SaveMode,
    pub result: Result<SaveOutcome, String>,
}

/// Run `f`, turning a panic into an error string. A dead worker would hang the UI.
fn guarded<R>(f: impl FnOnce() -> Result<R, String>) -> Result<R, String> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(_) => Err("internal error: the worker thread panicked".to_string()),
    }
}

/// Handles to both worker threads.
pub struct Workers {
    load_tx: Sender<LoadRequest>,
    load_rx: Receiver<LoadResult>,
    save_tx: Option<Sender<SaveRequest>>,
    save_rx: Receiver<SaveResult>,
    saver: Option<JoinHandle<()>>,
}

impl Workers {
    /// Start both threads. Each thread repaints `ctx` after it sends a result.
    pub fn spawn(ctx: &egui::Context) -> Workers {
        let (load_tx, load_req_rx) = mpsc::channel::<LoadRequest>();
        let (load_res_tx, load_rx) = mpsc::channel::<LoadResult>();
        let (save_tx, save_req_rx) = mpsc::channel::<SaveRequest>();
        let (save_res_tx, save_rx) = mpsc::channel::<SaveResult>();

        let loader_ctx = ctx.clone();
        thread::Builder::new()
            .name("tiltrs-loader".into())
            .spawn(move || {
                // Latest request wins: drain the queue before each load.
                while let Ok(mut req) = load_req_rx.recv() {
                    while let Ok(newer) = load_req_rx.try_recv() {
                        req = newer;
                    }
                    let result = guarded(|| {
                        let image = tiltrs_core::load(&req.path).map_err(|e| e.to_string())?;
                        let preview = image.preview(req.max_edge);
                        Ok((Arc::new(image), preview))
                    });
                    let msg = LoadResult {
                        generation: req.generation,
                        result,
                    };
                    if load_res_tx.send(msg).is_err() {
                        break;
                    }
                    loader_ctx.request_repaint();
                }
            })
            .expect("cannot start the loader thread");

        let saver_ctx = ctx.clone();
        let saver = thread::Builder::new()
            .name("tiltrs-saver".into())
            .spawn(move || {
                // FIFO: no job is dropped. The loop ends when the sender is dropped.
                while let Ok(req) = save_req_rx.recv() {
                    let result = guarded(|| {
                        tiltrs_core::save(&req.image, &req.params, req.mode)
                            .map_err(|e| e.to_string())
                    });
                    let msg = SaveResult {
                        path: req.image.path().to_path_buf(),
                        mode: req.mode,
                        result,
                    };
                    if save_res_tx.send(msg).is_err() {
                        // The UI is gone. Keep saving the rest of the queue.
                        log::debug!("save result dropped: the UI closed");
                    }
                    saver_ctx.request_repaint();
                }
            })
            .expect("cannot start the saver thread");

        Workers {
            load_tx,
            load_rx,
            save_tx: Some(save_tx),
            save_rx,
            saver: Some(saver),
        }
    }

    /// Queue a load. A newer request replaces an older one that waits.
    pub fn request_load(&self, req: LoadRequest) {
        if self.load_tx.send(req).is_err() {
            log::error!("the loader thread is gone");
        }
    }

    /// Queue a save.
    pub fn submit_save(&self, req: SaveRequest) {
        match &self.save_tx {
            Some(tx) if tx.send(req).is_ok() => {}
            _ => log::error!("the saver thread is gone"),
        }
    }

    /// The next finished load, if any.
    pub fn try_recv_load(&self) -> Option<LoadResult> {
        self.load_rx.try_recv().ok()
    }

    /// The next finished save, if any.
    pub fn try_recv_save(&self) -> Option<SaveResult> {
        self.save_rx.try_recv().ok()
    }

    /// Stop accepting saves and wait until the queued saves finish.
    pub fn shutdown(&mut self) {
        self.save_tx = None;
        if let Some(handle) = self.saver.take()
            && handle.join().is_err()
        {
            log::error!("the saver thread panicked");
        }
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.shutdown();
    }
}
