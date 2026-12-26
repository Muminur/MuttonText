// Shared utilities

pub mod memory;
pub mod process;

pub use memory::{clear_caches, PooledBuffer};

#[cfg(test)]
mod tests {
    #[test]
    fn test_utils_module_loads() {
        let _clear: fn() = super::clear_caches;
    }
}
