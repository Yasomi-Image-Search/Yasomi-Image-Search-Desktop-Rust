//! Opt-in renderer callback observations, never a presentation/GPU timing claim.
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

const MAX_SAMPLES: usize = 24_000;

#[derive(Default, serde::Serialize)]
struct Trace {
    notifier_status: String,
    graphics_api: String,
    completed_callbacks: u64,
    before_callback_intervals_ms: Vec<f64>,
    render_callback_spans_ms: Vec<f64>,
    #[serde(skip)]
    previous: Option<Instant>,
    #[serde(skip)]
    before: Option<Instant>,
}

pub struct Observation {
    path: std::path::PathBuf,
    trace: Rc<RefCell<Trace>>,
}

impl Observation {
    pub fn attach(window: &slint::Window) -> Option<Self> {
        let args: Vec<_> = std::env::args().collect();
        let path = args.windows(2).find(|p| p[0] == "--render-observation")?[1].clone();
        let trace = Rc::new(RefCell::new(Trace::default()));
        let captured = trace.clone();
        let result = window.set_rendering_notifier(move |state, api| {
            let now = Instant::now();
            let mut trace = captured.borrow_mut();
            trace.graphics_api = format!("{api:?}");
            match state {
                slint::RenderingState::BeforeRendering => {
                    if let Some(previous) = trace.previous {
                        if trace.before_callback_intervals_ms.len() < MAX_SAMPLES {
                            trace
                                .before_callback_intervals_ms
                                .push(now.duration_since(previous).as_secs_f64() * 1000.);
                        }
                    }
                    trace.previous = Some(now);
                    trace.before = Some(now);
                }
                slint::RenderingState::AfterRendering => {
                    trace.completed_callbacks += 1;
                    if let Some(before) = trace.before.take() {
                        if trace.render_callback_spans_ms.len() < MAX_SAMPLES {
                            trace
                                .render_callback_spans_ms
                                .push(now.duration_since(before).as_secs_f64() * 1000.);
                        }
                    }
                }
                _ => {}
            }
        });
        trace.borrow_mut().notifier_status = match result {
            Ok(()) => "registered".into(),
            Err(error) => format!("unavailable: {error:?}"),
        };
        Some(Self {
            path: path.into(),
            trace,
        })
    }

    pub fn save(self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let report = serde_json::json!({
            "schema_version": 1,
            "workload_id": "yasomi-native-synthetic-scroll-v1",
            "requested_renderer": std::env::var("SLINT_BACKEND").ok(),
            "source_commit": option_env!("YASOMI_SOURCE_COMMIT"),
            "observations": *self.trace.borrow(),
            "definitions": {
                "before_callback_intervals_ms": "wall-clock intervals between Slint BeforeRendering callbacks, bounded to 24000 samples; includes deliberate 100ms scroll steps and idle periods; not FPS or presentation intervals",
                "render_callback_spans_ms": "BeforeRendering to AfterRendering wall-clock spans; GPU execution and buffer presentation may follow; not GPU timing",
                "graphics_api": "API reported by Slint; does not identify physical hardware or establish hardware acceleration"
            }
        });
        std::fs::write(self.path, serde_json::to_vec_pretty(&report)?)?;
        Ok(())
    }
}
