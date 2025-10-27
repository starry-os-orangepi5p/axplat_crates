//! ARM Generic Interrupt Controller v3 (GICv3).

use arm_gicv3::{GicCpuInterface, GicDistributor, GicRedistributor};
use axplat::irq::{HandlerTable, IrqHandler};
use axplat::mem::VirtAddr;
use kspin::SpinNoIrq;
use lazyinit::LazyInit;

/// The maximum number of IRQs.
const MAX_IRQ_COUNT: usize = 1024;

static GICD: LazyInit<SpinNoIrq<GicDistributor>> = LazyInit::new();

// per-CPU, no lock
static GICR: LazyInit<GicRedistributor> = LazyInit::new();
static GICC: LazyInit<GicCpuInterface> = LazyInit::new();

static IRQ_HANDLER_TABLE: HandlerTable<MAX_IRQ_COUNT> = HandlerTable::new();

/// Enables or disables the given IRQ.
pub fn set_enable(irq_num: usize, enabled: bool) {
    trace!("GICv3 set enable: {} {}", irq_num, enabled);
    if irq_num < 32 {
        // SGI/PPI - use redistributor (per-CPU, no lock needed)
        // Note: This is a placeholder - proper per-CPU access needed
        warn!("Per-CPU GICR access not yet implemented for IRQ {}", irq_num);
    } else {
        // SPI - use distributor
        GICD.lock().set_enable(irq_num as u32, enabled);
    }
}

/// Registers an IRQ handler for the given IRQ.
///
/// It also enables the IRQ if the registration succeeds. It returns `false`
/// if the registration failed.
pub fn register_handler(irq_num: usize, handler: IrqHandler) -> bool {
    trace!("GICv3 register handler IRQ {}", irq_num);
    if IRQ_HANDLER_TABLE.register_handler(irq_num, handler) {
        set_enable(irq_num, true);
        return true;
    }
    warn!("register handler for IRQ {} failed", irq_num);
    false
}

/// Unregisters the IRQ handler for the given IRQ.
///
/// It also disables the IRQ if the unregistration succeeds. It returns the
/// existing handler if it is registered, `None` otherwise.
pub fn unregister_handler(irq_num: usize) -> Option<IrqHandler> {
    trace!("GICv3 unregister handler IRQ {}", irq_num);
    set_enable(irq_num, false);
    IRQ_HANDLER_TABLE.unregister_handler(irq_num)
}

/// Handles the IRQ.
///
/// It is called by the common interrupt handler. It should look up in the
/// IRQ handler table and calls the corresponding handler. If necessary, it
/// also acknowledges the interrupt controller after handling.
pub fn handle_irq(_unused: usize) {
    GICC.handle_irq(|irq_num| {
        trace!("GICv3 IRQ {}", irq_num);
        if !IRQ_HANDLER_TABLE.handle(irq_num as _) {
            warn!("Unhandled IRQ {}", irq_num);
        }
    });
}

/// Initializes GICD (for the primary CPU only).
///
/// # Arguments
/// * `gicd_base` - Virtual address of the GIC Distributor
/// * `gicr_base` - Virtual address of the GIC Redistributor for this CPU
pub fn init_gicd(gicd_base: VirtAddr, gicr_base: VirtAddr) {
    info!("Initialize GICv3...");
    info!("  GICD base: {:#x}", gicd_base.as_usize());
    info!("  GICR base: {:#x}", gicr_base.as_usize());

    // Initialize distributor
    GICD.init_once(SpinNoIrq::new(unsafe {
        GicDistributor::new(gicd_base.as_mut_ptr())
    }));
    GICD.lock().init();

    // Initialize redistributor for the primary CPU
    let mut gicr = unsafe { GicRedistributor::new(gicr_base.as_mut_ptr()) };
    gicr.init();
    GICR.init_once(gicr);

    // Initialize CPU interface for the primary CPU
    GICC.init_once(GicCpuInterface::new());
    GICC.init();
}

/// Initializes GICR and GICC for secondary CPUs.
///
/// It must be called after [`init_gicd`].
///
/// # Arguments
/// * `gicr_base` - Virtual address of the GIC Redistributor for this CPU
pub fn init_percpu(gicr_base: VirtAddr) {
    info!("Initialize GICv3 for CPU...");
    info!("  GICR base: {:#x}", gicr_base.as_usize());

    // Each CPU has its own redistributor
    let mut gicr = unsafe { GicRedistributor::new(gicr_base.as_mut_ptr()) };
    gicr.init();

    // Initialize CPU interface
    let gicc = GicCpuInterface::new();
    gicc.init();
}

/// Default implementation of [`axplat::irq::IrqIf`] using GICv3.
#[macro_export]
macro_rules! irqv3_if_impl {
    ($name:ident) => {
        struct $name;

        #[impl_plat_interface]
        impl axplat::irq::IrqIf for $name {
            /// Enables or disables the given IRQ.
            fn set_enable(irq: usize, enabled: bool) {
                $crate::gicv3::set_enable(irq, enabled);
            }

            /// Registers an IRQ handler for the given IRQ.
            ///
            /// It also enables the IRQ if the registration succeeds. It returns `false`
            /// if the registration failed.
            fn register(irq: usize, handler: axplat::irq::IrqHandler) -> bool {
                $crate::gicv3::register_handler(irq, handler)
            }

            /// Unregisters the IRQ handler for the given IRQ.
            ///
            /// It also disables the IRQ if the unregistration succeeds. It returns the
            /// existing handler if it is registered, `None` otherwise.
            fn unregister(irq: usize) -> Option<axplat::irq::IrqHandler> {
                $crate::gicv3::unregister_handler(irq)
            }

            /// Handles the IRQ.
            ///
            /// It is called by the common interrupt handler. It should look up in the
            /// IRQ handler table and calls the corresponding handler. If necessary, it
            /// also acknowledges the interrupt controller after handling.
            fn handle(irq: usize) {
                $crate::gicv3::handle_irq(irq)
            }
        }
    };
}
