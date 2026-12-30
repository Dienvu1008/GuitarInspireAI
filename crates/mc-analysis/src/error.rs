use std::fmt;

/// Invalid input or configuration. An input that is valid but too short or too quiet
/// is not an error: the result says so (an empty track, `KeyEstimate::Insufficient`).
#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisError {
    /// The sample rate is not finite or outside 8 kHz..=192 kHz.
    SampleRate(f32),
    /// A configuration value is out of range; the text names it.
    Config(String),
    /// A sample is NaN or infinite, at this index.
    NonFinite(usize),
}

impl fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SampleRate(r) => write!(f, "sample rate {r} Hz is outside 8 kHz to 192 kHz"),
            Self::Config(m) => write!(f, "invalid analysis configuration: {m}"),
            Self::NonFinite(i) => write!(f, "sample {i} is not a finite number"),
        }
    }
}

impl std::error::Error for AnalysisError {}
