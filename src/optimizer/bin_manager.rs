//! Multi-bin management for garment/fabric cutting use case.

use jagua_rs::probs::spp::entities::{SPInstance, SPProblem, SPSolution};
use std::collections::HashMap;

/// Manages multiple bins for multi-bin packing
pub struct BinManager {
    pub instance: SPInstance,
    pub bins: Vec<Bin>,
    pub max_strip_width: f32,
    pub strip_height: f32,
    pub item_to_bin: HashMap<(usize, usize), usize>,
}

/// Represents a single bin in multi-bin packing
pub struct Bin {
    pub index: usize,
    pub prob: SPProblem,
    pub items: Vec<(usize, usize)>,
}

/// Result of multi-bin optimization
#[derive(Debug, Clone)]
pub struct MultiBinResult {
    pub bin_solutions: Vec<BinSolutionResult>,
    pub total_time_secs: u64,
}

/// Solution result for a single bin
#[derive(Debug, Clone)]
pub struct BinSolutionResult {
    pub bin_index: usize,
    pub solution: SPSolution,
    pub items: Vec<(usize, usize)>,
    pub strip_width: f32,
    pub strip_height: f32,
    pub density: f32,
}

impl BinManager {
    pub fn new(instance: SPInstance, max_strip_width: f32, strip_height: f32) -> Self {
        Self {
            instance,
            bins: Vec::new(),
            max_strip_width,
            strip_height,
            item_to_bin: HashMap::new(),
        }
    }

    pub fn create_bin(&mut self) -> usize {
        let bin_index = self.bins.len();
        let prob = SPProblem::new(self.instance.clone());
        self.bins.push(Bin {
            index: bin_index,
            prob,
            items: Vec::new(),
        });
        bin_index
    }

    pub fn get_bin_mut(&mut self, bin_idx: usize) -> Option<&mut Bin> {
        self.bins.get_mut(bin_idx)
    }

    pub fn get_bin(&self, bin_idx: usize) -> Option<&Bin> {
        self.bins.get(bin_idx)
    }

    pub fn num_bins(&self) -> usize {
        self.bins.len()
    }

    pub fn assign_item_to_bin(&mut self, item_id: usize, instance_idx: usize, bin_idx: usize) {
        self.item_to_bin.insert((item_id, instance_idx), bin_idx);
        if let Some(bin) = self.bins.get_mut(bin_idx) {
            bin.items.push((item_id, instance_idx));
        }
    }
}

impl Bin {
    pub fn strip_width(&self) -> f32 {
        self.prob.strip_width()
    }

    pub fn change_strip_width(&mut self, width: f32) {
        self.prob.change_strip_width(width);
    }

    pub fn fit_strip(&mut self) {
        self.prob.fit_strip();
    }
}
