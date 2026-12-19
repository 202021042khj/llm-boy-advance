//! Glue: transport <-> HostLink <-> HostApp, one `step` per pump round trip.
use crate::host_app::HostApp;
use crate::protocol::session::HostLink;
use crate::transport::LinkTransport;

pub struct LinkDriver<T: LinkTransport> {
    pub transport: T,
    pub link: HostLink,
    pub app: HostApp,
    buf: Vec<u32>,
}

impl<T: LinkTransport> LinkDriver<T> {
    pub fn new(transport: T) -> Self {
        Self { transport, link: HostLink::new(), app: HostApp::default(), buf: Vec::new() }
    }
    pub fn step(&mut self, now_ms: u64) {
        self.buf.clear();
        self.transport.pull_tx_words(&mut self.buf);
        self.link.on_rom_words(&self.buf, now_ms);
        self.link.check_wall(now_ms);
        self.app.step(&mut self.link);
        let room = self.transport.rx_room();
        self.buf.clear();
        self.link.take_host_words(room, &mut self.buf);
        let n = self.transport.push_rx_words(&self.buf);
        debug_assert_eq!(n, self.buf.len());
    }
}
