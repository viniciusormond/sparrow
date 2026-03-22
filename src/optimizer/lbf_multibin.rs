//! Multi-bin Left-Bottom-Fill (LBF) builder using First Fit Decreasing (FFD) strategy.

use crate::eval::lbf_evaluator::LBFEvaluator;
use crate::eval::sample_eval::SampleEval;
use crate::optimizer::bin_manager::BinManager;
use crate::sample::search::{search_placement, SampleConfig};
use itertools::Itertools;
use log::{debug, info};
use ordered_float::OrderedFloat;
use std::cmp::Reverse;
use std::iter;
use jagua_rs::entities::Instance;
use jagua_rs::probs::spp::entities::{SPInstance, SPPlacement};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{Rng, SeedableRng};

/// Multi-bin LBF builder using First Fit Decreasing strategy
pub struct MultiBinLBFBuilder {
    pub bin_manager: BinManager,
    pub instance: SPInstance,
    pub rng: Xoshiro256PlusPlus,
    pub sample_config: SampleConfig,
    pub max_strip_width: f32,
    pub strip_height: f32,
    item_instance_counters: Vec<usize>,
}

impl MultiBinLBFBuilder {
    pub fn new(
        instance: SPInstance,
        rng: Xoshiro256PlusPlus,
        sample_config: SampleConfig,
        max_strip_width: f32,
        strip_height: f32,
    ) -> Self {
        let n_items = instance.items.len();
        let mut bin_manager = BinManager::new(instance.clone(), max_strip_width, strip_height);
        bin_manager.create_bin();

        Self {
            bin_manager,
            instance,
            rng,
            sample_config,
            max_strip_width,
            strip_height,
            item_instance_counters: vec![0; n_items],
        }
    }

    pub fn construct(mut self) -> Self {
        let n_items = self.instance.items.len();
        let initial_demands: Vec<usize> = self.bin_manager.bins[0].prob.item_demand_qtys.clone();

        let sorted_item_indices = (0..n_items)
            .sorted_by_cached_key(|id| {
                let item_shape = self.instance.item(*id).shape_cd.as_ref();
                let convex_hull_area = item_shape.surrogate().convex_hull_area;
                let diameter = item_shape.diameter;
                Reverse(OrderedFloat(convex_hull_area * diameter))
            })
            .map(|id| {
                let demand = initial_demands[id];
                iter::repeat(id).take(demand)
            })
            .flatten()
            .collect_vec();

        let total_items = sorted_item_indices.len();
        info!("[MULTI-BIN] Starting FFD placement for {} items with max_strip_width: {:.3}",
              total_items, self.max_strip_width);

        for item_id in sorted_item_indices {
            self.place_item_ffd(item_id);
        }

        for bin in &mut self.bin_manager.bins {
            bin.fit_strip();
        }

        info!("[MULTI-BIN] FFD complete: {} bins created", self.bin_manager.num_bins());
        for (i, bin) in self.bin_manager.bins.iter().enumerate() {
            info!("[MULTI-BIN] Bin {}: {} items, width: {:.3}",
                  i, bin.items.len(), bin.strip_width());
        }

        self
    }

    fn place_item_ffd(&mut self, item_id: usize) {
        let instance_idx = self.item_instance_counters[item_id];
        self.item_instance_counters[item_id] += 1;

        for bin_idx in 0..self.bin_manager.num_bins() {
            if self.try_place_in_bin(bin_idx, item_id, instance_idx) {
                debug!("[MULTI-BIN] Placed item {} (instance {}) in bin {}",
                       item_id, instance_idx, bin_idx);
                return;
            }
        }

        let new_bin_idx = self.bin_manager.create_bin();
        info!("[MULTI-BIN] Created new bin {} for item {} (instance {})",
              new_bin_idx, item_id, instance_idx);

        if !self.try_place_in_bin(new_bin_idx, item_id, instance_idx) {
            panic!(
                "Item {} cannot fit in a fresh bin with max_strip_width {:.3}. \
                 Item may be too large for the specified maximum width.",
                item_id, self.max_strip_width
            );
        }
    }

    fn try_place_in_bin(&mut self, bin_idx: usize, item_id: usize, instance_idx: usize) -> bool {
        match self.find_placement_in_bin(bin_idx, item_id) {
            Some(placement) => {
                let bin = self.bin_manager.get_bin_mut(bin_idx).unwrap();
                bin.prob.place_item(placement);
                bin.fit_strip();
                let current_width = bin.strip_width();

                if current_width <= self.max_strip_width {
                    self.bin_manager.assign_item_to_bin(item_id, instance_idx, bin_idx);
                    true
                } else {
                    self.undo_last_placement(bin_idx);
                    false
                }
            }
            None => {
                let bin = self.bin_manager.get_bin(bin_idx).unwrap();
                let current_width = bin.strip_width();
                let expanded_width = (current_width * 1.2).min(self.max_strip_width);

                if expanded_width > current_width {
                    let bin = self.bin_manager.get_bin_mut(bin_idx).unwrap();
                    bin.change_strip_width(expanded_width);
                    self.try_place_in_bin(bin_idx, item_id, instance_idx)
                } else {
                    false
                }
            }
        }
    }

    fn find_placement_in_bin(&mut self, bin_idx: usize, item_id: usize) -> Option<SPPlacement> {
        let bin = self.bin_manager.get_bin(bin_idx)?;
        let layout = &bin.prob.layout;
        let item = self.instance.item(item_id);
        let evaluator = LBFEvaluator::new(layout, item);

        let mut rng = Xoshiro256PlusPlus::seed_from_u64(self.rng.next_u64());
        let (best_sample, _) = search_placement(layout, item, None, evaluator, self.sample_config, &mut rng);

        match best_sample {
            Some((d_transf, SampleEval::Clear { .. })) => {
                Some(SPPlacement { item_id, d_transf })
            }
            _ => None
        }
    }

    fn undo_last_placement(&mut self, bin_idx: usize) {
        if let Some(bin) = self.bin_manager.get_bin_mut(bin_idx) {
            if let Some((key, _)) = bin.prob.layout.placed_items.iter().last() {
                bin.prob.remove_item(key);
            }
        }
    }

    pub fn into_bin_manager(self) -> BinManager {
        self.bin_manager
    }
}
