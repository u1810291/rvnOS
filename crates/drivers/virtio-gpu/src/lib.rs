//! virtio GPU, 2D only (VIRTIO 1.2 §5.7; command codes, structures and formats as Linux v6.12
//! `include/uapi/linux/virtio_gpu.h`).
//!
//! The driver owns one framebuffer in guest memory, attached as the backing store of host
//! resource 1 and shown on scanout 0 (§5.7.6.8 "Device Operation: controlq"):
//!
//! 1. `GET_DISPLAY_INFO`: the first enabled scanout and its size;
//! 2. `RESOURCE_CREATE_2D` in B8G8R8X8 (a `u32` pixel reads `0x00RRGGBB` on a little-endian
//!    CPU);
//! 3. `RESOURCE_ATTACH_BACKING` with the framebuffer (one contiguous entry);
//! 4. `SET_SCANOUT`.
//!
//! Drawing writes the framebuffer only; [`VirtioGpu::flush`] then sends
//! `TRANSFER_TO_HOST_2D` and `RESOURCE_FLUSH` for the changed rectangle, which is when the
//! display changes.
//!
//! Commands complete one at a time. The caller supplies the waiting policy as a closure
//! (spin at boot, sleep on the interrupt later); it returns `false` once its deadline has
//! passed, and the command fails with [`Error::Timeout`].

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec;

use mmio::dma::{DmaAllocator, DmaMemory};
use virtio::{Buffer, Transport, Virtqueue};

pub const DEVICE_ID: u32 = 16;

const CMD_GET_DISPLAY_INFO: u32 = 0x0100;
const CMD_RESOURCE_CREATE_2D: u32 = 0x0101;
const CMD_SET_SCANOUT: u32 = 0x0103;
const CMD_RESOURCE_FLUSH: u32 = 0x0104;
const CMD_TRANSFER_TO_HOST_2D: u32 = 0x0105;
const CMD_RESOURCE_ATTACH_BACKING: u32 = 0x0106;
const RESP_OK_NODATA: u32 = 0x1100;
const RESP_OK_DISPLAY_INFO: u32 = 0x1101;

const FORMAT_B8G8R8X8_UNORM: u32 = 2;
const MAX_SCANOUTS: usize = 16;
/// `struct virtio_gpu_ctrl_hdr`: le32 type, le32 flags, le64 fence_id, le32 ctx_id,
/// u8 ring_idx, u8 padding[3].
const HDR: usize = 24;
/// `struct virtio_gpu_resp_display_info`: the header, then 16 × {rect, le32 enabled,
/// le32 flags}.
const DISPLAY_INFO_SIZE: usize = HDR + MAX_SCANOUTS * 24;

const CONTROLQ: u16 = 0;
const QUEUE_SIZE: u16 = 8;
const RESOURCE: u32 = 1;
const SCANOUT: u32 = 0;
/// Command buffer: request at 0, response from here.
const RESP: usize = 2048;
pub const BYTES_PER_PIXEL: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Transport(virtio::Error),
    NotAGpu(u32),
    /// No scanout is enabled.
    NoDisplay,
    /// The device answered with this response type instead of success.
    Device(u32),
    Timeout,
}

impl From<virtio::Error> for Error {
    fn from(e: virtio::Error) -> Self {
        Error::Transport(e)
    }
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Error::Transport(e) => e.as_str(),
            Error::NotAGpu(_) => "not a GPU",
            Error::NoDisplay => "no enabled scanout",
            Error::Device(_) => "command failed",
            Error::Timeout => "command timed out",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// The part of `self` inside a `width` × `height` screen (empty if none).
    pub fn clip(self, width: u32, height: u32) -> Rect {
        let x = self.x.min(width);
        let y = self.y.min(height);
        Rect {
            x,
            y,
            width: self.width.min(width - x),
            height: self.height.min(height - y),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// The framebuffer and its size, once a scanout is set up.
struct Display<M> {
    fb: M,
    width: u32,
    height: u32,
}

/// Field order matters: `transport` drops first, resetting the device before the DMA
/// buffers are freed.
pub struct VirtioGpu<T: Transport, M: DmaMemory> {
    transport: T,
    queue: Virtqueue<M>,
    cmd: M,
    display: Option<Display<M>>,
    broken: bool,
}

impl<T: Transport, M: DmaMemory> VirtioGpu<T, M> {
    /// Initialises the device and shows a black framebuffer on the first enabled scanout.
    /// `wait` is called while a command is outstanding (see the crate docs).
    pub fn new<A: DmaAllocator<Memory = M>>(
        transport: T,
        alloc: &A,
        wait: &mut dyn FnMut() -> bool,
    ) -> Result<Self, Error> {
        if transport.device_id() != DEVICE_ID {
            return Err(Error::NotAGpu(transport.device_id()));
        }
        transport.negotiate(0)?;
        let size = transport.queue_size(CONTROLQ, QUEUE_SIZE)?;
        let queue = Virtqueue::new(alloc, size)?;
        let cmd = alloc.alloc(4096).ok_or(virtio::Error::OutOfMemory)?;
        // From here an error drops `gpu`, which resets the device before freeing buffers.
        let mut gpu = Self {
            transport,
            queue,
            cmd,
            display: None,
            broken: false,
        };
        gpu.transport.attach_queue(CONTROLQ, &gpu.queue)?;
        gpu.transport.driver_ok();

        gpu.command(
            CMD_GET_DISPLAY_INFO,
            &[],
            DISPLAY_INFO_SIZE,
            RESP_OK_DISPLAY_INFO,
            wait,
        )?;
        let (width, height) = (0..MAX_SCANOUTS)
            .map(|i| RESP + HDR + 24 * i)
            .find(|&at| gpu.cmd.read32(at + 16) != 0)
            .map(|at| (gpu.cmd.read32(at + 8), gpu.cmd.read32(at + 12)))
            .filter(|&(w, h)| w > 0 && h > 0)
            .ok_or(Error::NoDisplay)?;
        let bytes = width as usize * height as usize * BYTES_PER_PIXEL;
        let fb = alloc.alloc(bytes).ok_or(virtio::Error::OutOfMemory)?;
        let addr = fb.bus_address();
        gpu.display = Some(Display { fb, width, height });

        gpu.command(
            CMD_RESOURCE_CREATE_2D,
            &[RESOURCE, FORMAT_B8G8R8X8_UNORM, width, height],
            HDR,
            RESP_OK_NODATA,
            wait,
        )?;
        // nr_entries = 1, then `struct virtio_gpu_mem_entry`: le64 addr, le32 length,
        // le32 padding.
        gpu.command(
            CMD_RESOURCE_ATTACH_BACKING,
            &[
                RESOURCE,
                1,
                addr as u32,
                (addr >> 32) as u32,
                bytes as u32,
                0,
            ],
            HDR,
            RESP_OK_NODATA,
            wait,
        )?;
        // set_scanout: rect, le32 scanout_id, le32 resource_id.
        gpu.command(
            CMD_SET_SCANOUT,
            &[0, 0, width, height, SCANOUT, RESOURCE],
            HDR,
            RESP_OK_NODATA,
            wait,
        )?;
        Ok(gpu)
    }

    /// `(width, height)` of the scanout.
    pub fn size(&self) -> (u32, u32) {
        self.display
            .as_ref()
            .map_or((0, 0), |d| (d.width, d.height))
    }

    /// Fills `rect` (clipped to the screen) with `color` (`0x00RRGGBB`) in the framebuffer.
    pub fn fill_rect(&self, rect: Rect, color: u32) {
        let Some(d) = &self.display else {
            return;
        };
        let r = rect.clip(d.width, d.height);
        if r.is_empty() {
            return;
        }
        let row = vec![color.to_le_bytes(); r.width as usize].concat();
        for y in r.y..r.y + r.height {
            d.fb.write_bytes(d.offset(r.x, y), &row);
        }
    }

    /// The pixel at `(x, y)` in the framebuffer.
    pub fn pixel(&self, x: u32, y: u32) -> Option<u32> {
        let d = self.display.as_ref()?;
        (x < d.width && y < d.height).then(|| d.fb.read32(d.offset(x, y)))
    }

    /// The framebuffer memory with its width and height in pixels (4 bytes per pixel, rows
    /// packed: stride = width * 4).
    pub fn framebuffer(&self) -> Option<(&M, u32, u32)> {
        self.display.as_ref().map(|d| (&d.fb, d.width, d.height))
    }

    /// Bus address of the framebuffer (what the device was given).
    pub fn framebuffer_bus_address(&self) -> Option<u64> {
        self.display.as_ref().map(|d| d.fb.bus_address())
    }

    /// Copies `rect` (clipped) of the framebuffer to the host and shows it.
    pub fn flush(&mut self, rect: Rect, wait: &mut dyn FnMut() -> bool) -> Result<(), Error> {
        let Some(d) = &self.display else {
            return Err(Error::NoDisplay);
        };
        let r = rect.clip(d.width, d.height);
        if r.is_empty() {
            return Ok(());
        }
        let offset = d.offset(r.x, r.y) as u64;
        // transfer_to_host_2d: rect, le64 offset, le32 resource_id, le32 padding.
        self.command(
            CMD_TRANSFER_TO_HOST_2D,
            &[
                r.x,
                r.y,
                r.width,
                r.height,
                offset as u32,
                (offset >> 32) as u32,
                RESOURCE,
                0,
            ],
            HDR,
            RESP_OK_NODATA,
            wait,
        )?;
        // resource_flush: rect, le32 resource_id, le32 padding.
        self.command(
            CMD_RESOURCE_FLUSH,
            &[r.x, r.y, r.width, r.height, RESOURCE, 0],
            HDR,
            RESP_OK_NODATA,
            wait,
        )
    }

    /// Acknowledges the device interrupt (returns the causes).
    pub fn ack_interrupt(&self) -> u32 {
        self.transport.ack_interrupt()
    }

    /// Sends one command (a header of type `ty`, then `body` as little-endian words) and
    /// waits for a response of type `expect`. A timeout resets the device, which then stays
    /// out of service: a late completion must not land in a reused command buffer.
    fn command(
        &mut self,
        ty: u32,
        body: &[u32],
        resp_len: usize,
        expect: u32,
        wait: &mut dyn FnMut() -> bool,
    ) -> Result<(), Error> {
        if self.broken {
            return Err(Error::Timeout);
        }
        self.cmd.fill(0, HDR, 0);
        self.cmd.write32(0, ty);
        for (i, &w) in body.iter().enumerate() {
            self.cmd.write32(HDR + 4 * i, w);
        }
        self.cmd.write32(RESP, 0);
        let base = self.cmd.bus_address();
        let head = self.queue.add(&[
            Buffer::readable(base, (HDR + 4 * body.len()) as u32),
            Buffer::writable(base + RESP as u64, resp_len as u32),
        ])?;
        self.transport.notify(CONTROLQ);
        loop {
            if let Some(used) = self.queue.pop_used()? {
                if used.head != head {
                    return Err(virtio::Error::BadUsedId(used.head.into()).into());
                }
                break;
            }
            if !wait() {
                let _ = self.transport.reset();
                self.broken = true;
                return Err(Error::Timeout);
            }
        }
        match self.cmd.read32(RESP) {
            t if t == expect => Ok(()),
            t => Err(Error::Device(t)),
        }
    }
}

impl<M: DmaMemory> Display<M> {
    fn offset(&self, x: u32, y: u32) -> usize {
        (y as usize * self.width as usize + x as usize) * BYTES_PER_PIXEL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::mock::{MockDma, MockIo, MockRam};
    use std::cell::RefCell;
    use std::rc::Rc;
    use virtio::MmioTransport;
    use virtio::mock::{Desc, MockDevice};

    /// What the host side of the model holds.
    #[derive(Default)]
    struct Host {
        /// Scanouts as (width, height, enabled).
        scanouts: Vec<(u32, u32, bool)>,
        resource: Option<(u32, u32, u32)>, // id, width, height
        backing: Option<(u64, u32)>,
        image: Vec<u32>,
        scanout_resource: Option<u32>,
        /// What the display shows (updated by RESOURCE_FLUSH).
        screen: Vec<u32>,
        commands: Vec<u32>,
        fail: Option<u32>,
    }

    fn words(ram: &MockRam, d: &Desc) -> Vec<u32> {
        let b = ram.bytes(d.addr, d.len as usize);
        b.chunks(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect()
    }

    fn respond(ram: &MockRam, d: &Desc, ty: u32) -> u32 {
        ram.write_u32(d.addr, ty);
        HDR as u32
    }

    fn handle(h: &mut Host, ram: &MockRam, descs: &[Desc]) -> u32 {
        let req = words(ram, &descs[0]);
        let (ty, body) = (req[0], &req[6..]);
        let resp = &descs[1];
        h.commands.push(ty);
        if h.fail == Some(ty) {
            return respond(ram, resp, 0x1205); // ERR_INVALID_PARAMETER
        }
        match ty {
            CMD_GET_DISPLAY_INFO => {
                assert_eq!(resp.len as usize, DISPLAY_INFO_SIZE);
                for (i, &(w, hh, en)) in h.scanouts.iter().enumerate() {
                    let at = resp.addr + (HDR + 24 * i) as u64;
                    ram.write_u32(at + 8, w);
                    ram.write_u32(at + 12, hh);
                    ram.write_u32(at + 16, en as u32);
                }
                respond(ram, resp, RESP_OK_DISPLAY_INFO);
                DISPLAY_INFO_SIZE as u32
            }
            CMD_RESOURCE_CREATE_2D => {
                assert_eq!(body[1], FORMAT_B8G8R8X8_UNORM);
                h.resource = Some((body[0], body[2], body[3]));
                h.image = vec![0; (body[2] * body[3]) as usize];
                respond(ram, resp, RESP_OK_NODATA)
            }
            CMD_RESOURCE_ATTACH_BACKING => {
                assert_eq!((body[0], body[1]), (RESOURCE, 1));
                let (_, w, hh) = h.resource.unwrap();
                let len = body[4];
                assert!(len >= w * hh * 4, "backing too small");
                h.backing = Some((u64::from(body[3]) << 32 | u64::from(body[2]), len));
                respond(ram, resp, RESP_OK_NODATA)
            }
            CMD_SET_SCANOUT => {
                assert_eq!(body[4], 0, "scanout 0");
                h.scanout_resource = Some(body[5]);
                respond(ram, resp, RESP_OK_NODATA)
            }
            CMD_TRANSFER_TO_HOST_2D => {
                let (x, y, w, hh) = (body[0], body[1], body[2], body[3]);
                let offset = u64::from(body[5]) << 32 | u64::from(body[4]);
                let (_, rw, _) = h.resource.unwrap();
                assert_eq!(
                    offset,
                    u64::from((y * rw + x) * 4),
                    "offset of the rect origin"
                );
                let (addr, _) = h.backing.unwrap();
                for row in y..y + hh {
                    for col in x..x + w {
                        let px = ram.read_u32(addr + u64::from((row * rw + col) * 4));
                        h.image[(row * rw + col) as usize] = px;
                    }
                }
                respond(ram, resp, RESP_OK_NODATA)
            }
            CMD_RESOURCE_FLUSH => {
                assert_eq!(h.scanout_resource, Some(body[4]));
                h.screen = h.image.clone();
                respond(ram, resp, RESP_OK_NODATA)
            }
            other => panic!("unexpected command {other:#x}"),
        }
    }

    fn gpu_model(scanouts: &[(u32, u32, bool)]) -> (MockDevice, Rc<RefCell<Host>>) {
        let dev = MockDevice::new(DEVICE_ID, 0, &[64, 16]);
        let host = Rc::new(RefCell::new(Host {
            scanouts: scanouts.to_vec(),
            ..Host::default()
        }));
        let h = host.clone();
        dev.on_request(move |ram, queue, descs| {
            assert_eq!(queue, CONTROLQ);
            Some(handle(&mut h.borrow_mut(), ram, descs))
        });
        (dev, host)
    }

    fn no_wait() -> bool {
        panic!("the model answers at notify time")
    }

    type Gpu<'a> = VirtioGpu<MmioTransport<&'a MockIo>, MockDma>;

    #[test]
    fn first_frame_reaches_the_screen() {
        let (dev, host) = gpu_model(&[(0, 0, false), (64, 48, true)]);
        let mut gpu: Gpu = VirtioGpu::new(dev.transport(), &dev.ram, &mut no_wait).unwrap();
        assert_eq!(gpu.size(), (64, 48), "first enabled scanout");
        assert_eq!(
            host.borrow().commands,
            [
                CMD_GET_DISPLAY_INFO,
                CMD_RESOURCE_CREATE_2D,
                CMD_RESOURCE_ATTACH_BACKING,
                CMD_SET_SCANOUT
            ]
        );
        gpu.fill_rect(Rect::new(0, 0, 64, 48), 0x0020_2840);
        gpu.fill_rect(Rect::new(10, 20, 4, 2), 0x00ff_0000);
        assert_eq!(gpu.pixel(10, 20), Some(0x00ff_0000));
        assert!(
            host.borrow().screen.is_empty(),
            "nothing shown before a flush"
        );
        gpu.flush(Rect::new(0, 0, 64, 48), &mut no_wait).unwrap();
        let h = host.borrow();
        assert_eq!(h.screen[0], 0x0020_2840);
        assert_eq!(h.screen[20 * 64 + 10], 0x00ff_0000);
        assert_eq!(h.screen[21 * 64 + 13], 0x00ff_0000);
        assert_eq!(h.screen[21 * 64 + 14], 0x0020_2840);
    }

    #[test]
    fn partial_flushes_transfer_only_their_rectangle() {
        let (dev, host) = gpu_model(&[(32, 32, true)]);
        let mut gpu: Gpu = VirtioGpu::new(dev.transport(), &dev.ram, &mut no_wait).unwrap();
        gpu.fill_rect(Rect::new(0, 0, 32, 32), 0x0000_00ff);
        gpu.flush(Rect::new(8, 8, 4, 4), &mut no_wait).unwrap();
        let h = host.borrow();
        assert_eq!(h.screen[8 * 32 + 8], 0xff);
        assert_eq!(h.screen[0], 0, "outside the flushed rect");
    }

    #[test]
    fn drawing_and_flushing_clip_to_the_screen() {
        let (dev, host) = gpu_model(&[(16, 16, true)]);
        let mut gpu: Gpu = VirtioGpu::new(dev.transport(), &dev.ram, &mut no_wait).unwrap();
        gpu.fill_rect(Rect::new(12, 12, 100, 100), 0x00ab_cdef);
        gpu.fill_rect(Rect::new(500, 0, 1, 1), 0x0012_3456); // entirely off-screen
        assert_eq!(gpu.pixel(15, 15), Some(0x00ab_cdef));
        assert_eq!(gpu.pixel(16, 0), None);
        gpu.flush(Rect::new(12, 12, 1000, 1000), &mut no_wait)
            .unwrap();
        assert_eq!(host.borrow().screen[15 * 16 + 15], 0x00ab_cdef);
        let commands = host.borrow().commands.len();
        gpu.flush(Rect::new(20, 20, 5, 5), &mut no_wait).unwrap();
        assert_eq!(
            host.borrow().commands.len(),
            commands,
            "empty rect: no commands"
        );
        assert_eq!(Rect::new(10, 3, 0, 1).clip(16, 16), Rect::new(10, 3, 0, 1));
    }

    #[test]
    fn no_enabled_scanout_is_an_error() {
        let (dev, _) = gpu_model(&[(640, 480, false)]);
        let r: Result<Gpu, _> = VirtioGpu::new(dev.transport(), &dev.ram, &mut no_wait);
        assert_eq!(r.err(), Some(Error::NoDisplay));
        assert_eq!(dev.status(), 0, "device reset on failure");
    }

    #[test]
    fn device_errors_are_reported() {
        let (dev, host) = gpu_model(&[(16, 16, true)]);
        host.borrow_mut().fail = Some(CMD_SET_SCANOUT);
        let r: Result<Gpu, _> = VirtioGpu::new(dev.transport(), &dev.ram, &mut no_wait);
        assert_eq!(r.err(), Some(Error::Device(0x1205)));
    }

    #[test]
    fn a_silent_device_times_out_and_is_reset() {
        let (dev, host) = gpu_model(&[(16, 16, true)]);
        let mut gpu: Gpu = VirtioGpu::new(dev.transport(), &dev.ram, &mut no_wait).unwrap();
        dev.on_request(|_, _, _| None);
        let mut polls = 0;
        let mut deadline = || {
            polls += 1;
            polls < 3
        };
        assert_eq!(
            gpu.flush(Rect::new(0, 0, 1, 1), &mut deadline),
            Err(Error::Timeout)
        );
        assert_eq!(polls, 3);
        assert_eq!(dev.status(), 0);
        assert_eq!(
            gpu.flush(Rect::new(0, 0, 1, 1), &mut no_wait),
            Err(Error::Timeout)
        );
        assert_eq!(
            host.borrow().commands.len(),
            4,
            "no command after the reset"
        );
    }

    #[test]
    fn wrong_device_type_is_refused() {
        let dev = MockDevice::new(2, 0, &[8]);
        let r: Result<Gpu, _> = VirtioGpu::new(dev.transport(), &dev.ram, &mut no_wait);
        assert_eq!(r.err(), Some(Error::NotAGpu(2)));
    }
}
