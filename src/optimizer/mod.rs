use crate::config::*;
use crate::consts::LBF_SAMPLE_CONFIG;
use crate::optimizer::compress::compression_phase;
use crate::optimizer::explore::exploration_phase;
use crate::optimizer::lbf::LBFBuilder;
use crate::optimizer::lbf_multibin::MultiBinLBFBuilder;
use crate::optimizer::bin_manager::BinSolutionResult;
use crate::optimizer::separator::Separator;
use crate::util::listener::{ReportType, SolutionListener, MultiBinSolutionListener};
use crate::util::terminator::Terminator;
use jagua_rs::entities::Instance;
use jagua_rs::probs::spp::entities::{SPInstance, SPSolution};
use log::info;
use rand::{Rng, SeedableRng};
use std::time::Duration;
use rand::rngs::Xoshiro256PlusPlus;

pub mod lbf;
pub mod separator;
mod worker;
pub mod explore;
pub mod compress;
pub mod bin_manager;
pub mod lbf_multibin;

///Algorithm 11 from https://doi.org/10.48550/arXiv.2509.13329
pub fn optimize(
    instance: SPInstance,
    mut rng: Xoshiro256PlusPlus,
    sol_listener: &mut impl SolutionListener,
    terminator: &mut impl Terminator,
    expl_config: &ExplorationConfig,
    cmpr_config: &CompressionConfig,
    initial_solution: Option<&SPSolution>,
    container_border_offset: f32,
) -> SPSolution {
    let mut next_rng = || Xoshiro256PlusPlus::seed_from_u64(rng.next_u64());
    
    // First build an initial solution if none is provided
    let start_prob = match initial_solution {
        None => {
            let builder = LBFBuilder::new(instance.clone(), next_rng(), LBF_SAMPLE_CONFIG).construct();
            builder.prob
        }
        Some(init_sol) => {
            info!("[OPT] warm starting from provided initial solution");
            let mut prob = jagua_rs::probs::spp::entities::SPProblem::new(instance.clone());
            prob.restore(init_sol);
            prob
        }
    };

    // Begin by executing the exploration phase
    terminator.new_timeout(expl_config.time_limit);
    let mut expl_separator = Separator::new(instance.clone(), start_prob, next_rng(), expl_config.separator_config, container_border_offset);
    let solutions = exploration_phase(
        &instance,
        &mut expl_separator,
        sol_listener,
        terminator,
        expl_config,
    );
    let final_explore_sol = solutions.last().unwrap().clone();

    // Start the compression phase from the final solution from the exploration phase
    terminator.new_timeout(cmpr_config.time_limit);
    let mut cmpr_separator = Separator::new(expl_separator.instance, expl_separator.prob, next_rng(), cmpr_config.separator_config, container_border_offset);
    let cmpr_sol = compression_phase(
        &instance,
        &mut cmpr_separator,
        &final_explore_sol,
        sol_listener,
        terminator,
        cmpr_config,
    );

    sol_listener.report(ReportType::Final, &cmpr_sol, &instance);

    // Return the final compressed solution
    cmpr_sol
}

/// Multi-bin optimization for garment/fabric cutting use case.
/// Uses First Fit Decreasing (FFD) strategy with maximum strip width constraint.
pub fn optimize_multi_bin(
    instance: SPInstance,
    mut rng: Xoshiro256PlusPlus,
    sol_listener: &mut impl MultiBinSolutionListener,
    terminator: &mut impl Terminator,
    expl_config: &ExplorationConfig,
    cmpr_config: &CompressionConfig,
    multi_bin_config: &MultiBinConfig,
    strip_height: f32,
    container_border_offset: f32,
) -> bin_manager::MultiBinResult {
    let start_time = std::time::Instant::now();
    let mut next_rng = || Xoshiro256PlusPlus::seed_from_u64(rng.next_u64());

    let max_strip_width = multi_bin_config.max_strip_width
        .expect("max_strip_width required for multi-bin optimization");

    info!("[MULTI-BIN] Starting multi-bin optimization with max_strip_width: {:.3}", max_strip_width);

    let builder = MultiBinLBFBuilder::new(
        instance.clone(),
        next_rng(),
        LBF_SAMPLE_CONFIG,
        max_strip_width,
        strip_height,
    ).construct();

    let mut bin_manager = builder.into_bin_manager();
    let n_bins = bin_manager.num_bins();

    info!("[MULTI-BIN] FFD phase created {} bins", n_bins);

    let mut bin_solutions = Vec::with_capacity(n_bins);
    let total_items: usize = bin_manager.bins.iter().map(|b| b.items.len()).sum();

    for bin_idx in 0..n_bins {
        let bin = &bin_manager.bins[bin_idx];
        let bin_items = bin.items.len();
        let bin_ratio = bin_items as f32 / total_items as f32;

        let bin_explore_dur = Duration::from_secs_f32(
            expl_config.time_limit.as_secs_f32() * bin_ratio
        );
        let bin_compress_dur = Duration::from_secs_f32(
            cmpr_config.time_limit.as_secs_f32() * bin_ratio
        );

        info!("[MULTI-BIN] Optimizing bin {}/{} ({} items, {:.1}s explore, {:.1}s compress)",
              bin_idx + 1, n_bins, bin_items, bin_explore_dur.as_secs_f32(), bin_compress_dur.as_secs_f32());

        sol_listener.set_current_bin(bin_idx);

        let mut bin_expl_config = *expl_config;
        bin_expl_config.time_limit = bin_explore_dur;

        let mut bin_cmpr_config = *cmpr_config;
        bin_cmpr_config.time_limit = bin_compress_dur;

        let bin_prob = std::mem::replace(
            &mut bin_manager.bins[bin_idx].prob,
            jagua_rs::probs::spp::entities::SPProblem::new(instance.clone())
        );

        terminator.new_timeout(bin_expl_config.time_limit);
        let mut expl_separator = Separator::new(
            instance.clone(),
            bin_prob,
            next_rng(),
            bin_expl_config.separator_config,
            container_border_offset,
        );

        let solutions = exploration_phase(
            &instance,
            &mut expl_separator,
            sol_listener,
            terminator,
            &bin_expl_config,
        );
        let final_explore_sol = solutions.last().unwrap().clone();

        terminator.new_timeout(bin_cmpr_config.time_limit);
        let mut cmpr_separator = Separator::new(
            expl_separator.instance,
            expl_separator.prob,
            next_rng(),
            bin_cmpr_config.separator_config,
            container_border_offset,
        );

        let bin_solution = compression_phase(
            &instance,
            &mut cmpr_separator,
            &final_explore_sol,
            sol_listener,
            terminator,
            &bin_cmpr_config,
        );

        let strip_width = bin_solution.strip_width() - container_border_offset;
        let total_item_area: f32 = bin_manager.bins[bin_idx].items.iter()
            .map(|(item_id, _)| instance.item(*item_id).shape_cd.as_ref().area)
            .sum();
        let density = total_item_area / (strip_width * strip_height);

        sol_listener.report_bin(bin_idx, ReportType::Final, &bin_solution, &instance);

        bin_solutions.push(BinSolutionResult {
            bin_index: bin_idx,
            solution: bin_solution,
            items: bin_manager.bins[bin_idx].items.clone(),
            strip_width,
            strip_height,
            density,
        });

        info!("[MULTI-BIN] Bin {} complete: width={:.3}, density={:.1}%",
              bin_idx, strip_width, density * 100.0);
    }

    let total_time_secs = start_time.elapsed().as_secs();
    let total_strip_width: f32 = bin_solutions.iter().map(|b| b.strip_width).sum();
    let avg_density: f32 = bin_solutions.iter().map(|b| b.density).sum::<f32>() / n_bins as f32;

    info!("[MULTI-BIN] Optimization complete: {} bins, total_width={:.3}, avg_density={:.1}%",
          n_bins, total_strip_width, avg_density * 100.0);

    bin_manager::MultiBinResult {
        bin_solutions,
        total_time_secs,
    }
}