use crate::EPOCH;
use anyhow::{Context, Result};
use clap::Parser;
use jagua_rs::probs::spp::io::ext_repr::{ExtSPInstance, ExtSPSolution};
use log::{log, Level, LevelFilter};
use serde::{Deserialize, Serialize};
use std::fs;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use svg::Document;

#[derive(Parser)]
pub struct MainCli {
    /// Path to input file (mandatory)
    #[arg(short = 'i', long, help = "Path to the input JSON file, or a solution JSON file for warm starting")]
    pub input: String,

    /// Global time limit in seconds (mutually exclusive with -e and -c)
    #[arg(short = 't', long, conflicts_with_all = &["exploration", "compression"], help = "Set a global time limit (in seconds)")]
    pub global_time: Option<u64>,

    /// Exploration time limit in seconds (requires compression time)
    #[arg(short = 'e', long, requires = "compression", help = "Set the exploration phase time limit (in seconds)")]
    pub exploration: Option<u64>,

    /// Compression time limit in seconds (requires exploration time)
    #[arg(short = 'c', long, requires = "exploration", help = "Set the compression phase time limit (in seconds)")]
    pub compression: Option<u64>,

    /// Enable early and automatic termination
    #[arg(short = 'x', long, help = "Enable early termination of the optimization process")]
    pub early_termination: bool,

    #[arg(short = 's', long, help = "Fixed seed for the random number generator")]
    pub rng_seed: Option<u64>,

    #[arg(short = 'm', long, help = "Minimum separation distance between items")]
    pub min_separation: Option<f32>,

    #[arg(short = 'd', long, help = "Target density (0.0-1.0) to stop optimization early (e.g., 0.80 for 80%)")]
    pub target_density: Option<f32>,

    /// Maximum strip width per bin (enables multi-bin mode for garment/fabric cutting)
    #[arg(long, help = "Maximum strip width per bin (enables multi-bin mode)")]
    pub max_strip_width: Option<f32>,

    /// Redistribute items between bins after optimization to improve efficiency
    #[arg(long, help = "Redistribute items between bins after optimization")]
    pub redistribute: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ExtSPOutput {
    #[serde(flatten)]
    pub instance: ExtSPInstance,
    pub solution: ExtSPSolution,
}

/// Output structure for multi-bin packing (garment/fabric cutting)
#[derive(Serialize, Deserialize, Clone)]
pub struct MultiBinSPOutput {
    #[serde(flatten)]
    pub instance: ExtSPInstance,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_strip_width: Option<f32>,
    pub solution: MultiBinSolution,
}

/// Solution containing multiple bins
#[derive(Serialize, Deserialize, Clone)]
pub struct MultiBinSolution {
    pub bins: Vec<BinSolution>,
    pub summary: MultiBinSummary,
    pub run_time_sec: u64,
}

/// Solution for a single bin
#[derive(Serialize, Deserialize, Clone)]
pub struct BinSolution {
    pub bin_index: usize,
    pub strip_width: f32,
    pub strip_height: f32,
    pub density: f32,
    pub placed_items: Vec<PlacedItemOutput>,
}

/// Output representation of a placed item
#[derive(Serialize, Deserialize, Clone)]
pub struct PlacedItemOutput {
    pub item_id: usize,
    pub transformation: TransformationOutput,
}

/// Transformation applied to an item
#[derive(Serialize, Deserialize, Clone)]
pub struct TransformationOutput {
    pub rotation: f32,
    pub translation: [f32; 2],
}

/// Summary of multi-bin solution
#[derive(Serialize, Deserialize, Clone)]
pub struct MultiBinSummary {
    pub total_bins: usize,
    pub total_strip_width: f32,
    pub average_density: f32,
    pub total_items_placed: usize,
}

pub fn init_logger(level_filter: LevelFilter, log_file_path: &Path) -> Result<()> {
    //remove old log file
    let _ = fs::remove_file(log_file_path);
    fern::Dispatch::new()
        // Perform allocation-free log formatting
        .format(|out, message, record| {
            let handle = std::thread::current();
            let thread_name = handle.name().unwrap_or("-");

            let duration = EPOCH.elapsed();
            let sec = duration.as_secs() % 60;
            let min = (duration.as_secs() / 60) % 60;
            let hours = (duration.as_secs() / 60) / 60;

            let prefix = format!(
                "[{}] [{:0>2}:{:0>2}:{:0>2}] <{}>",
                record.level(),
                hours,
                min,
                sec,
                thread_name,
            );

            out.finish(format_args!("{:<25}{}", prefix, message))
        })
        // Add blanket level filter -
        .level(level_filter)
        .chain(std::io::stdout())
        .chain(fern::log_file(log_file_path)?)
        .apply()?;
    log!(
        Level::Info,
        "[EPOCH]: {}",
        jiff::Timestamp::now()
    );
    Ok(())
}


pub fn write_svg(document: &Document, path: &Path, log_lvl: Level) -> Result<()> {
    //make sure the parent directory exists
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).context("could not create parent directory for svg file")?;
    }
    svg::save(path, document)?;
    log!(log_lvl,
        "[IO] svg exported to file://{}",
        fs::canonicalize(path)
            .expect("could not canonicalize path")
            .to_str()
            .unwrap()
    );
    Ok(())
}

pub fn write_json(json: &impl Serialize, path: &Path, log_lvl: Level) -> Result<()> {
    let file = File::create(path)?;
    serde_json::to_writer_pretty(file, json)?;
    log!(log_lvl,
        "[IO] json exported to file://{}",
        fs::canonicalize(path)
            .expect("could not canonicalize path")
            .to_str()
            .unwrap()
    );
    Ok(())
}

pub fn read_spp_input(path: &Path) -> Result<(ExtSPInstance, Option<ExtSPSolution>)> {
    let input_str = fs::read_to_string(path).context("could not read input file")?;
    //try parsing a full output (instance + solution)
    match serde_json::from_str::<ExtSPOutput>(&input_str) {
        Ok(ext_output) => {
            Ok((ext_output.instance, Some(ext_output.solution)))
        }
        Err(_) => {
            //try parsing just the instance
            let ext_instance = serde_json::from_str::<ExtSPInstance>(&input_str)
                .context("could not parse instance from input file")?;
            Ok((ext_instance, None))
        }
    }
}
