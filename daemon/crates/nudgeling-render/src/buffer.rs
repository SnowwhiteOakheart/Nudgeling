//! A buffer that is only written when its content changes.

use wgpu::{Buffer, BufferDescriptor, BufferUsages, Device, Queue};

#[derive(Debug)]
pub(crate) struct Cached {
    label: &'static str,
    usage: BufferUsages,
    pub buffer: Buffer,
    last: Vec<u8>,
}

impl Cached {
    pub fn new(device: &Device, label: &'static str, usage: BufferUsages, size: usize) -> Self {
        let usage = usage | BufferUsages::COPY_DST;
        Self {
            label,
            usage,
            buffer: create(device, label, usage, size),
            last: Vec::new(),
        }
    }

    /// `data` is a multiple of 4 bytes. Grows the buffer if needed.
    pub fn write(&mut self, device: &Device, queue: &Queue, data: &[u8]) {
        if data == self.last {
            return;
        }
        if data.len() as u64 > self.buffer.size() {
            self.buffer = create(
                device,
                self.label,
                self.usage,
                data.len().next_power_of_two(),
            );
        }
        queue.write_buffer(&self.buffer, 0, data);
        self.last.clear();
        self.last.extend_from_slice(data);
    }
}

fn create(device: &Device, label: &'static str, usage: BufferUsages, size: usize) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size: size.max(64) as u64,
        usage,
        mapped_at_creation: false,
    })
}
