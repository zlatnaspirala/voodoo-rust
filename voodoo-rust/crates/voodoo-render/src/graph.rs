use voodoo_rhi::RhiCommandEncoder;

/// Lightweight RenderGraph pass descriptor enforcing single-responsibility pass sequencing.
pub struct RenderGraph {
    pass_names: Vec<&'static str>,
}

impl Default for RenderGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderGraph {
    pub fn new() -> Self {
        Self {
            pass_names: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.pass_names.clear();
    }

    pub fn record<F>(&mut self, name: &'static str, encoder: &mut dyn RhiCommandEncoder, exec: F)
    where
        F: FnOnce(&mut dyn RhiCommandEncoder),
    {
        self.pass_names.push(name);
        exec(encoder);
    }

    pub fn executed_passes(&self) -> &[&'static str] {
        &self.pass_names
    }
}
