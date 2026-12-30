//! Private RAM disk for KMiri block tests. No host block device is opened.
use alloc::{boxed::Box, vec, vec::Vec};

use irq_framework::{HwIrq, IrqDomainId, IrqId};
use rdif_block::{
    BatchSubmitDisposition, BatchSubmitResult, BlkError, BlockController, CompletedRequest,
    CompletionSink, ControlEvent, ControllerEvent, ControllerState, ControllerUpdate, DeviceInfo,
    DriverGeneric, HardIrqHandler, HardwareQueue, IrqAck, IrqEndpoint, IrqQueueMask, OwnedRequest,
    OwnedRequestBatch, QueueInfo, QueueLimits, RequestId, RequestOp, SubmissionSink,
    dma_api::{DeviceDma, DmaCoherency, DmaConstraints, DmaDeviceInfo, DmaDomainId},
};

use super::{
    BlockError, BlockIrqAction, BlockIrqRegistration, BlockIrqSource, BlockResult, RawSpinLock,
    RdifBlockDevice,
};

const SECTOR: usize = 512;
const DEPTH: usize = 16;
pub(super) const IRQ: IrqId = IrqId::new(IrqDomainId(u16::MAX), HwIrq(0));
static LINE: RawSpinLock<Option<(bool, BlockIrqAction)>> = RawSpinLock::new(None);

struct Registration;
pub(super) fn register(action: BlockIrqAction) -> BlockResult<Box<dyn BlockIrqRegistration>> {
    let mut line = LINE.lock_irqsave();
    if line.is_some() {
        return Err(BlockError::ResourceBusy);
    }
    *line = Some((false, action));
    Ok(Box::new(Registration))
}
impl BlockIrqRegistration for Registration {
    fn enable(&self) -> BlockResult {
        LINE.lock_irqsave().as_mut().unwrap().0 = true;
        Ok(())
    }
    fn disable_and_synchronize(&self) -> BlockResult {
        LINE.lock_irqsave().as_mut().unwrap().0 = false;
        Ok(())
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        let old = LINE.lock_irqsave().take();
        drop(old);
    }
}
struct Completion;
impl HardIrqHandler for Completion {
    fn ack(&mut self) -> IrqAck {
        IrqAck::cleared(IrqQueueMask::from_queue(0), ControlEvent::new(0, 0))
    }
}

pub(super) fn device(bytes: Vec<u8>) -> RdifBlockDevice {
    assert!(bytes.len().is_multiple_of(SECTOR));
    let info = DeviceInfo::new((bytes.len() / SECTOR) as u64, SECTOR);
    RdifBlockDevice::new_with_irqs(
        "kmiri-ram",
        [BlockIrqSource {
            source_id: 0,
            irq: IRQ,
        }],
        Box::new(Controller {
            info,
            bytes: Some(bytes),
        }),
    )
}

struct Controller {
    info: DeviceInfo,
    bytes: Option<Vec<u8>>,
}
impl DriverGeneric for Controller {
    fn name(&self) -> &str {
        "kmiri-ram"
    }
}
impl BlockController for Controller {
    fn device_info(&self) -> DeviceInfo {
        self.info
    }
    fn max_io_queues(&self) -> usize {
        1
    }
    fn advance(&mut self, event: ControllerEvent) -> Result<ControllerUpdate, BlkError> {
        match event {
            ControllerEvent::Start { .. } => {
                let dma = axklib::dma::device(DmaDeviceInfo::new(
                    DmaDomainId::Direct,
                    DmaCoherency::Coherent,
                    DmaConstraints::new(u64::MAX),
                ));
                let mut limits = QueueLimits::simple(8192, dma.info());
                limits.dma_length_alignment = SECTOR;
                limits.max_blocks_per_request = 16;
                limits.max_inflight = DEPTH;
                limits.max_submit_batch = DEPTH;
                limits.supports_flush = true;
                let queue = Queue {
                    info: QueueInfo {
                        id: 0,
                        device: self.info,
                        limits,
                    },
                    bytes: self.bytes.take().ok_or(BlkError::Io)?,
                    dma,
                    next: 0,
                    done: Vec::with_capacity(DEPTH),
                };
                Ok(ControllerUpdate::with_resources(
                    ControllerState::Ready,
                    vec![Box::new(queue)],
                    vec![IrqEndpoint::new(
                        0,
                        IrqQueueMask::from_queue(0),
                        Box::new(Completion),
                    )],
                ))
            }
            ControllerEvent::Shutdown | ControllerEvent::Watchdog { .. } => {
                Ok(ControllerUpdate::state(ControllerState::Shutdown))
            }
            _ => Ok(ControllerUpdate::state(ControllerState::Ready)),
        }
    }
}
struct Queue {
    info: QueueInfo,
    bytes: Vec<u8>,
    dma: DeviceDma,
    next: usize,
    done: Vec<CompletedRequest>,
}
impl Queue {
    fn transfer(&mut self, id: RequestId, request: OwnedRequest) -> CompletedRequest {
        // The controller is software-only. Reclaim CPU ownership before
        // copying and return the same buffer through the completion sink.
        let mut data = request.data.map(|d| d.into_cpu_buffer());
        let range = usize::try_from(request.lba)
            .ok()
            .and_then(|n| n.checked_mul(SECTOR))
            .and_then(|start| self.bytes.get_mut(start..))
            .and_then(|rest| rest.get_mut(..request.block_count as usize * SECTOR));
        let result = match (request.op, range, data.as_mut()) {
            (RequestOp::Read, Some(src), Some(buf)) if src.len() == buf.len().get() => {
                buf.copy_from_slice_cpu(src);
                Ok(())
            }
            (RequestOp::Write, Some(dst), Some(buf)) if dst.len() == buf.len().get() => {
                dst.copy_from_slice(buf.as_slice_cpu());
                Ok(())
            }
            (RequestOp::Flush, _, None) => Ok(()),
            _ => Err(BlkError::Io),
        };
        CompletedRequest::new(
            id,
            result,
            data.map(|d| d.prepare_for_device().complete_without_device()),
        )
    }
}
impl HardwareQueue for Queue {
    fn id(&self) -> usize {
        0
    }
    fn info(&self) -> QueueInfo {
        self.info
    }
    fn dma(&self) -> &DeviceDma {
        &self.dma
    }
    fn submit_batch_owned(
        &mut self,
        requests: &mut OwnedRequestBatch,
        sink: &mut dyn SubmissionSink,
    ) -> BatchSubmitResult {
        let mut count = 0;
        while self.done.len() < DEPTH {
            let Some(req) = requests.pop_front() else {
                break;
            };
            self.next += 1;
            let id = RequestId::new(self.next);
            let result = self.transfer(id, req);
            self.done.push(result);
            sink.accepted(id);
            count += 1;
        }
        BatchSubmitResult::new(
            count,
            if requests.is_empty() {
                BatchSubmitDisposition::Continue
            } else {
                BatchSubmitDisposition::QueueFull
            },
        )
    }
    fn commit_submissions(&mut self) -> Result<(), BlkError> {
        // Latch completion through the ordinary block IRQ action. The worker
        // drains it after it has reconciled all newly accepted request IDs.
        let mut line = LINE.lock_irqsave();
        let Some((true, action)) = line.as_mut() else {
            return Err(BlkError::Io);
        };
        action.run();
        Ok(())
    }
    fn drain_completions(&mut self, sink: &mut dyn CompletionSink) -> Result<(), BlkError> {
        for req in self.done.drain(..) {
            sink.complete(req)
        }
        Ok(())
    }
    fn shutdown(&mut self, sink: &mut dyn CompletionSink) -> Result<(), BlkError> {
        self.drain_completions(sink)
    }
}
