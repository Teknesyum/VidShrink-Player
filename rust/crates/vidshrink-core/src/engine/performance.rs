use serde::{Deserialize, Serialize};

pub const HEAVY_LOAD_CORES: f64 = 1.0;
pub const CPU_ACCOUNTING_TOLERANCE: f64 = 1.5;
pub const NOT_CPU_BOUND_TOLERANCE: f64 = 1.25;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderCost {
    pub codec: String,
    pub succeeded: bool,
    pub cpu_ms: f64,
    pub wall_ms: i64,
    pub video_ms: f64,
}

impl EncoderCost {
    pub fn missing(codec: impl Into<String>) -> Self {
        Self {
            codec: codec.into(),
            succeeded: false,
            cpu_ms: 0.0,
            wall_ms: 0,
            video_ms: 0.0,
        }
    }
    pub fn is_hardware(&self) -> bool {
        super::codec::is_hardware(&self.codec)
    }
    pub fn realtime_cores(&self) -> f64 {
        if self.video_ms <= 0.0 {
            0.0
        } else {
            self.wall_ms as f64 / self.video_ms
        }
    }
    pub fn realtime_factor(&self) -> f64 {
        if self.wall_ms <= 0 {
            0.0
        } else {
            self.video_ms / self.wall_ms as f64
        }
    }
    pub fn reported_cpu_parallelism(&self) -> f64 {
        if self.wall_ms <= 0 {
            0.0
        } else {
            self.cpu_ms / self.wall_ms as f64
        }
    }
    fn usable(&self) -> bool {
        self.succeeded && self.video_ms > 0.0 && self.wall_ms > 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FindingCode {
    NotMeasured,
    NoHardwareEncoder,
    HardwareEncoderFailed,
    HardwarePathWorks,
    HardwareNotCpuBound,
    HardwareCpuCostNotMeasured,
    HardwarePipelineHeadroom,
    SoftwareRealtimeCost,
    SoftwareCostsCores,
    SoftwareCostIsSmall,
    CpuAccountingUnreliable,
    BudgetExhausted,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub code: FindingCode,
    pub codec: String,
    pub realtime_cores: f64,
    pub realtime_factor: f64,
    pub factor: f64,
    pub cpu_ms: f64,
    pub wall_ms: i64,
    pub logical_cores: i32,
    pub budget_ms: i64,
}

impl Finding {
    fn new(code: FindingCode) -> Self {
        Self {
            code,
            codec: String::new(),
            realtime_cores: 0.0,
            realtime_factor: 0.0,
            factor: 0.0,
            cpu_ms: 0.0,
            wall_ms: 0,
            logical_cores: 0,
            budget_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RecordingImpact {
    Unknown,
    HardwareOffload,
    SoftwareLightLoad,
    SoftwareHeavyLoad,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceResult {
    pub impact: RecordingImpact,
    pub hardware_codec: String,
    pub software_codec: String,
    pub hardware_pipeline_realtime_factor: f64,
    pub software_realtime_cores: f64,
    pub logical_cores: i32,
    pub elapsed_ms: i64,
    pub cpu_accounting_factor: f64,
    pub findings: Vec<Finding>,
}

impl PerformanceResult {
    pub fn not_measured() -> Self {
        Self {
            impact: RecordingImpact::Unknown,
            hardware_codec: String::new(),
            software_codec: String::new(),
            hardware_pipeline_realtime_factor: 0.0,
            software_realtime_cores: 0.0,
            logical_cores: 0,
            elapsed_ms: 0,
            cpu_accounting_factor: 0.0,
            findings: vec![Finding::new(FindingCode::NotMeasured)],
        }
    }
    pub fn cpu_accounting_trustworthy(&self) -> bool {
        self.cpu_accounting_factor > 0.0 && self.cpu_accounting_factor <= CPU_ACCOUNTING_TOLERANCE
    }
    pub fn software_measured(&self) -> bool {
        !self.software_codec.is_empty()
    }
    pub fn hardware_measured(&self) -> bool {
        !self.hardware_codec.is_empty()
    }
    pub fn budget_exhausted(&self) -> bool {
        self.findings
            .iter()
            .any(|f| f.code == FindingCode::BudgetExhausted)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Context {
    pub logical_cores: i32,
    pub elapsed_ms: i64,
    pub budget_ms: i64,
    pub hardware_encoder_present: bool,
    pub cpu_accounting_factor: f64,
}

pub fn evaluate(
    software: Option<&EncoderCost>,
    hardware_single: Option<&EncoderCost>,
    hardware_free: Option<&EncoderCost>,
    context: Context,
) -> PerformanceResult {
    use FindingCode::*;
    let Context {
        logical_cores,
        elapsed_ms,
        budget_ms,
        hardware_encoder_present,
        cpu_accounting_factor,
    } = context;
    let sw = software.filter(|cost| cost.usable());
    let hw = hardware_single.filter(|cost| cost.usable());
    let free = hardware_free.filter(|cost| cost.usable());
    let logical_cores = logical_cores.max(1);
    let budget = (budget_ms > 0 && elapsed_ms > budget_ms).then(|| Finding {
        wall_ms: elapsed_ms,
        budget_ms,
        ..Finding::new(BudgetExhausted)
    });
    let mut result = PerformanceResult {
        logical_cores,
        elapsed_ms,
        cpu_accounting_factor,
        ..PerformanceResult::not_measured()
    };
    if sw.is_none() && hw.is_none() {
        result.findings.extend(budget);
        return result;
    }
    result.findings.clear();
    let findings = &mut result.findings;

    let spread = hw
        .zip(free)
        .map(|(single, free)| single.wall_ms as f64 / free.wall_ms as f64);
    let not_cpu_bound = spread.is_some_and(|spread| spread <= NOT_CPU_BOUND_TOLERANCE);
    if let Some(hw) = hw {
        result.hardware_codec.clone_from(&hw.codec);
        result.hardware_pipeline_realtime_factor = hw.realtime_factor();
        findings.push(Finding {
            codec: hw.codec.clone(),
            ..Finding::new(HardwarePathWorks)
        });
        if let Some(spread) = spread.filter(|_| not_cpu_bound) {
            findings.push(Finding {
                codec: hw.codec.clone(),
                factor: spread,
                ..Finding::new(HardwareNotCpuBound)
            });
        }
        findings.push(Finding {
            codec: hw.codec.clone(),
            wall_ms: hw.wall_ms,
            realtime_factor: hw.realtime_factor(),
            ..Finding::new(HardwarePipelineHeadroom)
        });
        if not_cpu_bound {
            findings.push(Finding {
                codec: hw.codec.clone(),
                factor: cpu_accounting_factor,
                ..Finding::new(HardwareCpuCostNotMeasured)
            });
        }
    } else if hardware_encoder_present {
        findings.push(Finding {
            codec: hardware_single
                .map(|cost| cost.codec.clone())
                .unwrap_or_default(),
            ..Finding::new(HardwareEncoderFailed)
        });
    } else {
        findings.push(Finding::new(NoHardwareEncoder));
    }

    if let Some(sw) = sw {
        result.software_codec.clone_from(&sw.codec);
        result.software_realtime_cores = sw.realtime_cores();
        findings.push(Finding {
            codec: sw.codec.clone(),
            realtime_cores: sw.realtime_cores(),
            cpu_ms: sw.cpu_ms,
            wall_ms: sw.wall_ms,
            logical_cores,
            ..Finding::new(SoftwareRealtimeCost)
        });
    }

    if not_cpu_bound {
        result.impact = RecordingImpact::HardwareOffload;
    } else if let Some(sw) = sw {
        let heavy = sw.realtime_cores() >= HEAVY_LOAD_CORES;
        result.impact = if heavy {
            RecordingImpact::SoftwareHeavyLoad
        } else {
            RecordingImpact::SoftwareLightLoad
        };
        let code = if heavy {
            SoftwareCostsCores
        } else {
            SoftwareCostIsSmall
        };
        findings.push(Finding {
            codec: sw.codec.clone(),
            realtime_cores: sw.realtime_cores(),
            logical_cores,
            ..Finding::new(code)
        });
    }
    if cpu_accounting_factor <= 0.0 || cpu_accounting_factor > CPU_ACCOUNTING_TOLERANCE {
        findings.push(Finding {
            factor: cpu_accounting_factor,
            ..Finding::new(CpuAccountingUnreliable)
        });
    }
    findings.extend(budget);
    if result.impact == RecordingImpact::Unknown {
        findings.insert(0, Finding::new(NotMeasured));
    }
    result
}
