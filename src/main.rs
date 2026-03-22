extern crate core;

use clap::Parser as Clap;
use jagua_rs::io::import::Importer;
use jagua_rs::io::export::int_to_ext_transformation;
use jagua_rs::entities::Instance;
use log::{info, warn, Level};
use rand::SeedableRng;
use sparrow::config::*;
use sparrow::optimizer::{optimize, optimize_multi_bin};
use sparrow::optimizer::bin_manager::MultiBinResult;
use sparrow::util::io;
use sparrow::util::io::{ExtSPOutput, MainCli, MultiBinSPOutput, MultiBinSolution, BinSolution, PlacedItemOutput, TransformationOutput, MultiBinSummary};
use sparrow::EPOCH;
use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Result};
use rand::rngs::Xoshiro256PlusPlus;
use sparrow::consts::{DEFAULT_COMPRESS_TIME_RATIO, DEFAULT_EXPLORE_TIME_RATIO, DEFAULT_FAIL_DECAY_RATIO_CMPR, DEFAULT_MAX_CONSEQ_FAILS_EXPL, LOG_LEVEL_FILTER_DEBUG, LOG_LEVEL_FILTER_RELEASE};
use sparrow::util::ctrlc_terminator::CtrlCTerminator;
use sparrow::util::svg_exporter::{SvgExporter, MultiBinSvgExporter};

pub const OUTPUT_DIR: &str = "output";

pub const LIVE_DIR: &str = "data/live";

fn main() -> Result<()>{
    let mut config = DEFAULT_SPARROW_CONFIG;

    fs::create_dir_all(OUTPUT_DIR)?;
    let log_file_path = format!("{}/log.txt", OUTPUT_DIR);
    match cfg!(debug_assertions) {
        true => io::init_logger(LOG_LEVEL_FILTER_DEBUG, Path::new(&log_file_path))?,
        false => io::init_logger(LOG_LEVEL_FILTER_RELEASE, Path::new(&log_file_path))?,
    }

    let args = MainCli::parse();
    let input_file_path = &args.input;
    let (explore_dur, compress_dur) = match (args.global_time, args.exploration, args.compression) {
        (Some(gt), None, None) => {
            (Duration::from_secs(gt).mul_f32(DEFAULT_EXPLORE_TIME_RATIO), Duration::from_secs(gt).mul_f32(DEFAULT_COMPRESS_TIME_RATIO))
        },
        (None, Some(et), Some(ct)) => {
            (Duration::from_secs(et), Duration::from_secs(ct))
        },
        (None, None, None) => {
            warn!("[MAIN] no time limit specified");
            (Duration::from_secs(600).mul_f32(DEFAULT_EXPLORE_TIME_RATIO), Duration::from_secs(600).mul_f32(DEFAULT_COMPRESS_TIME_RATIO))
        },
        _ => bail!("invalid cli pattern (clap should have caught this)"),
    };
    config.expl_cfg.time_limit = explore_dur;
    config.cmpr_cfg.time_limit = compress_dur;
    if args.early_termination {
        config.expl_cfg.max_conseq_failed_attempts = Some(DEFAULT_MAX_CONSEQ_FAILS_EXPL);
        config.cmpr_cfg.shrink_decay = ShrinkDecayStrategy::FailureBased(DEFAULT_FAIL_DECAY_RATIO_CMPR);
        warn!("[MAIN] early termination enabled!");
    }
    if let Some(arg_rng_seed) = args.rng_seed {
        config.rng_seed = Some(arg_rng_seed as usize);
    }
    if let Some(target) = args.target_density {
        config.expl_cfg.target_density = Some(target);
        info!("[MAIN] target density set to {:.1}%", target * 100.0);
    }

    info!("[MAIN] configured to explore for {}s and compress for {}s", explore_dur.as_secs(), compress_dur.as_secs());

    let rng = match config.rng_seed {
        Some(seed) => {
            info!("[MAIN] using seed: {}", seed);
            Xoshiro256PlusPlus::seed_from_u64(seed as u64)
        },
        None => {
            let seed = rand::random();
            warn!("[MAIN] no seed provided, using: {}", seed);
            Xoshiro256PlusPlus::seed_from_u64(seed)
        }
    };

    info!("[MAIN] system time: {}", jiff::Timestamp::now());

    let (mut ext_instance, ext_solution) = io::read_spp_input(Path::new(&input_file_path))?;

    let min_separation = args.min_separation.or(config.min_item_separation);

    // Store original strip_height for output, then adjust for jagua-rs deflation compensation.
    // The adjustment needs to be 2*min_separation because:
    // - Container is deflated by min_separation/2 on EACH side (top+bottom = min_separation total)
    // - Items are inflated by min_separation/2 on EACH side (top+bottom = min_separation total)
    // - Total height loss for original items: 2 * min_separation
    let original_strip_height = ext_instance.strip_height;
    ext_instance.strip_height += 2.0 * min_separation.unwrap_or(0.0);

    let importer = Importer::new(config.cde_config, config.poly_simpl_tolerance, min_separation, config.narrow_concavity_cutoff_ratio);
    let instance = jagua_rs::probs::spp::io::import_instance(&importer, &ext_instance)?;

    let initial_solution = ext_solution.map(|e|
        jagua_rs::probs::spp::io::import_solution(&instance, &e)
    );

    // Calculate offset to correct strip_width output, compensating for both sides.
    // jagua-rs inflates the container by min_separation on each side (left+right = 2*min_separation).
    let container_border_offset = 2.0 * min_separation.unwrap_or(0.0);

    info!("[MAIN] loaded instance {} with #{} items", ext_instance.name, instance.total_item_qty());

    let mut ctrlc_terminator = CtrlCTerminator::new();

    // Check if multi-bin mode is enabled
    if let Some(max_strip_width) = args.max_strip_width {
        // Multi-bin mode
        config.multi_bin_cfg.max_strip_width = Some(max_strip_width);
        config.multi_bin_cfg.redistribute = args.redistribute;

        info!("[MAIN] Multi-bin mode enabled with max_strip_width: {:.3}", max_strip_width);

        let intermediate_svg_dir = match cfg!(feature = "only_final_svg") {
            true => None,
            false => Some(format!("{OUTPUT_DIR}/sols_{}", ext_instance.name))
        };

        let mut multi_bin_exporter = MultiBinSvgExporter::new(
            ext_instance.name.clone(),
            OUTPUT_DIR.to_string(),
            intermediate_svg_dir
        );

        let multi_bin_result = optimize_multi_bin(
            instance.clone(),
            rng,
            &mut multi_bin_exporter,
            &mut ctrlc_terminator,
            &config.expl_cfg,
            &config.cmpr_cfg,
            &config.multi_bin_cfg,
            original_strip_height,
            container_border_offset,
        );

        // Generate multi-bin JSON output (use original_strip_height for reporting)
        let json_path = format!("{OUTPUT_DIR}/final_{}.json", ext_instance.name);
        let json_output = create_multi_bin_output(&ext_instance, &instance, &multi_bin_result, max_strip_width, original_strip_height);
        io::write_json(&json_output, Path::new(json_path.as_str()), Level::Info)?;

        info!("[MAIN] Multi-bin optimization complete: {} bins", multi_bin_result.bin_solutions.len());
    } else {
        // Single-bin mode (original behavior)
        let mut svg_exporter = {
            let final_svg_path = Some(format!("{OUTPUT_DIR}/final_{}.svg", ext_instance.name));

            let intermediate_svg_dir = match cfg!(feature = "only_final_svg") {
                true => None,
                false => Some(format!("{OUTPUT_DIR}/sols_{}", ext_instance.name))
            };

            let live_svg_path = match cfg!(feature = "live_svg") {
                true => Some(format!("{LIVE_DIR}/.live_solution.svg")),
                false => None
            };

            SvgExporter::new(
                final_svg_path,
                intermediate_svg_dir,
                live_svg_path
            )
        };

        let solution = optimize(
            instance.clone(),
            rng,
            &mut svg_exporter,
            &mut ctrlc_terminator,
            &config.expl_cfg,
            &config.cmpr_cfg,
            initial_solution.as_ref(),
            container_border_offset,
        );

        // Restore original strip_height for output (was inflated for jagua-rs compensation)
        ext_instance.strip_height = original_strip_height;

        let json_path = format!("{OUTPUT_DIR}/final_{}.json", ext_instance.name);
        let mut json_output = ExtSPOutput {
            instance: ext_instance,
            solution: jagua_rs::probs::spp::io::export(&instance, &solution, *EPOCH)
        };
        // Correct strip_width by removing container_border_offset inflation
        json_output.solution.strip_width -= container_border_offset;
        io::write_json(&json_output, Path::new(json_path.as_str()), Level::Info)?;
    }

    Ok(())
}

/// Creates the multi-bin output JSON structure
fn create_multi_bin_output(
    ext_instance: &jagua_rs::probs::spp::io::ext_repr::ExtSPInstance,
    instance: &jagua_rs::probs::spp::entities::SPInstance,
    result: &MultiBinResult,
    max_strip_width: f32,
    strip_height: f32,
) -> MultiBinSPOutput {
    let bins: Vec<BinSolution> = result.bin_solutions.iter().map(|bin_result| {
        let placed_items: Vec<PlacedItemOutput> = bin_result.solution.layout_snapshot.placed_items.iter().map(|(_, pi)| {
            let item = instance.item(pi.item_id);
            let ext_transf = int_to_ext_transformation(&pi.d_transf, &item.shape_orig.pre_transform);

            // Normalize rotation from [0, 360) to [-180, 180) to match single-bin output
            let rotation_deg = ext_transf.rotation().to_degrees();
            let normalized_rotation = if rotation_deg > 180.0 {
                rotation_deg - 360.0
            } else {
                rotation_deg
            };
            PlacedItemOutput {
                item_id: pi.item_id,
                transformation: TransformationOutput {
                    rotation: normalized_rotation,
                    translation: [ext_transf.translation().0, ext_transf.translation().1],
                },
            }
        }).collect();

        BinSolution {
            bin_index: bin_result.bin_index,
            strip_width: bin_result.strip_width,
            strip_height,
            density: bin_result.density,
            placed_items,
        }
    }).collect();

    let total_bins = bins.len();
    let total_strip_width: f32 = bins.iter().map(|b| b.strip_width).sum();
    let average_density: f32 = if total_bins > 0 {
        bins.iter().map(|b| b.density).sum::<f32>() / total_bins as f32
    } else {
        0.0
    };
    let total_items_placed: usize = bins.iter().map(|b| b.placed_items.len()).sum();

    MultiBinSPOutput {
        instance: ext_instance.clone(),
        max_strip_width: Some(max_strip_width),
        solution: MultiBinSolution {
            bins,
            summary: MultiBinSummary {
                total_bins,
                total_strip_width,
                average_density,
                total_items_placed,
            },
            run_time_sec: result.total_time_secs,
        },
    }
}
