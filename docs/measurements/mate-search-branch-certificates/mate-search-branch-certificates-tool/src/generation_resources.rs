use std::io;

use serde_json::{Value, json};

use crate::resources::process_kib;

#[derive(Default)]
pub(crate) struct GraphResources {
    pub(crate) vertices_len: usize,
    pub(crate) vertices_capacity: usize,
    pub(crate) timed_vertices_capacity: usize,
    pub(crate) edges_len: usize,
    pub(crate) edges_capacity: usize,
    pub(crate) stacked_edges: usize,
    pub(crate) opened_edges: u64,
    pub(crate) index_len: usize,
    pub(crate) index_capacity: usize,
    pub(crate) index_bytes: usize,
    pub(crate) vertex_key_bytes: usize,
    pub(crate) peak_bytes: usize,
}

impl GraphResources {
    pub(crate) fn report(&self) -> Value {
        json!({
            "vertices_len": self.vertices_len,
            "vertices_capacity": self.vertices_capacity,
            "timed_vertices_capacity": self.timed_vertices_capacity,
            "edges_len": self.edges_len,
            "edges_capacity": self.edges_capacity,
            "stacked_edges": self.stacked_edges,
            "opened_edges": self.opened_edges,
            "index_len": self.index_len,
            "index_capacity": self.index_capacity,
            "index_bytes": self.index_bytes,
            "vertex_key_bytes": self.vertex_key_bytes,
            "counted_peak_bytes": self.peak_bytes,
        })
    }
}

pub(crate) fn reset_branch_high_water_marks() -> io::Result<()> {
    const CLEAR_REFS: &str = "/proc/self/clear_refs";
    std::fs::write(CLEAR_REFS, b"5").map_err(|error| {
        io::Error::new(error.kind(), format!("resetting VmHWM via {CLEAR_REFS}: {error}"))
    })?;
    #[cfg(feature = "alloc-diagnostics")]
    crate::alloc_diagnostics::reset_peak();
    Ok(())
}

pub(crate) fn sample_process(row: &mut Value) -> io::Result<()> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    row["vm_size_kib"] = json!(process_kib(&status, "VmSize:")?);
    row["vm_rss_kib"] = json!(process_kib(&status, "VmRSS:")?);
    row["vm_hwm_kib"] = json!(process_kib(&status, "VmHWM:")?);
    #[cfg(feature = "alloc-diagnostics")]
    {
        let (current, peak) = crate::alloc_diagnostics::bytes();
        row["heap_bytes"] = json!(current);
        row["heap_peak_bytes"] = json!(peak);
    }
    Ok(())
}
