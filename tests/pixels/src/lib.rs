//! `ww_pixels` end to end: two mock strips on `ww_device::Server` through `tests_common::start_device` (one with
//! every item, one without the optional `frame` sink), the generated client through the real host event loop.

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use tests_common::TestDevice;
    use wire_weaver::prelude::*;
    use ww_error::CommonErrorOwned;
    use ww_pixels::{
        Brightness, Count, Effect, FrameOwned, FramePixelsOwned, Index, Period, Pixel, PixelKind,
        Rgb, Rgbw,
    };

    /// Pixels of the mock strip: shorter than one frame, so a frame of the whole strip fits.
    const PIXELS: usize = 6;

    /// State shared between the test and the full server.
    struct Strip {
        effect: Effect,
        colour: Rgbw,
        period: Period,
        brightness: Brightness,
        /// The frame being drawn.
        drawing: [Rgbw; PIXELS],
        /// What the strip shows: `drawing` as it was when a frame reached the last pixel.
        shown: Option<[Rgbw; PIXELS]>,
        frames: u32,
    }

    impl Default for Strip {
        fn default() -> Self {
            Self {
                effect: Effect::Off,
                colour: Rgbw::default(),
                period: Period::bounded(3000),
                brightness: Brightness::bounded(50),
                drawing: [Rgbw::default(); PIXELS],
                shown: None,
                frames: 0,
            }
        }
    }

    impl Strip {
        /// A frame as an RGBW strip takes it: pixels from `first` on, past the end left out, shown once the
        /// frame reaches the last pixel.
        fn draw(&mut self, frame: &ww_pixels::Frame<'_>) {
            let first = usize::from(frame.first.get());
            let colours: Vec<Rgbw> = match &frame.pixels {
                ww_pixels::FramePixels::Rgb(p) => p.iter().map(|c| c.unwrap().into()).collect(),
                ww_pixels::FramePixels::Rgbw(p) => p.iter().map(|c| c.unwrap()).collect(),
                ww_pixels::FramePixels::Unknown(_) => return,
            };
            for (i, c) in colours.iter().enumerate() {
                if let Some(px) = self.drawing.get_mut(first + i) {
                    *px = *c;
                }
            }
            self.frames += 1;
            if first + colours.len() >= PIXELS {
                self.shown = Some(self.drawing);
            }
        }
    }

    /// Every item implemented; refuses `Reactive`, which a strip without input has no use for.
    mod full_server {
        use super::*;
        use tests_common::TestProcessEvents;
        use wire_weaver::BlockingEventOut;

        pub struct Server {
            pub strip: Arc<Mutex<Strip>>,
        }

        #[expect(
            clippy::unused_self,
            reason = "the generated dispatch calls every handler as a method"
        )]
        #[expect(
            clippy::needless_pass_by_value,
            reason = "the generated dispatch hands every argument over by value"
        )]
        impl Server {
            fn set_strip_effect(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                value: Effect,
            ) -> SetResult<CommonError<'_>> {
                if value == Effect::Reactive {
                    return SetError(CommonError::Unsupported);
                }
                self.strip.lock().unwrap().effect = value;
                Set
            }

            fn get_strip_effect(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
            ) -> GetResult<Effect, CommonError<'_>> {
                Value(self.strip.lock().unwrap().effect)
            }

            fn set_strip_colour(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                value: Rgbw,
            ) -> SetResult<CommonError<'_>> {
                self.strip.lock().unwrap().colour = value;
                Set
            }

            fn get_strip_colour(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
            ) -> GetResult<Rgbw, CommonError<'_>> {
                Value(self.strip.lock().unwrap().colour)
            }

            fn set_strip_period(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                value: Period,
            ) -> SetResult<CommonError<'_>> {
                self.strip.lock().unwrap().period = value;
                Set
            }

            fn get_strip_period(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
            ) -> GetResult<Period, CommonError<'_>> {
                Value(self.strip.lock().unwrap().period)
            }

            fn set_strip_brightness(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                value: Brightness,
            ) -> SetResult<CommonError<'_>> {
                self.strip.lock().unwrap().brightness = value;
                Set
            }

            fn get_strip_brightness(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
            ) -> GetResult<Brightness, CommonError<'_>> {
                Value(self.strip.lock().unwrap().brightness)
            }

            fn sideband_strip_frame(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                _sideband: ww_client_server::StreamSideband,
            ) -> Option<ww_client_server::StreamSideband> {
                None
            }

            fn write_strip_frame(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                value: ww_pixels::Frame<'_>,
            ) {
                self.strip.lock().unwrap().draw(&value);
            }
        }

        impl api_impl::PixelsTestConsts for Server {
            const STRIP_PIXELS: Count<Pixel, u16> = Count::new(PIXELS as u16);
            const STRIP_PIXEL_KIND: PixelKind = PixelKind::Rgbw;
        }

        pub mod api_impl {
            wire_weaver::ww_codegen!(
                pixels_api :: PixelsTest for super::Server,
                server = true, no_alloc = true, use_async = false,
                method_model = "_=immediate",
                property_model = "_=get_set",
            );
        }

        impl TestProcessEvents for Server {
            type Medium = ();

            fn process_request_from<'a>(
                &mut self,
                origin: &wire_weaver::CallContext,
                bytes: &[u8],
                scratch: &'a mut [u8],
                out: &mut impl BlockingEventOut,
                medium: (),
            ) -> Result<&'a [u8], ShrinkWrapError> {
                self.process_request_from(origin, bytes, scratch, out, medium)
            }
        }
    }

    /// Without the `frame` sink: the strip's settings as plain fields (`value_on_changed`), as a firmware backing
    /// them with a settings group serves them.
    mod lite_server {
        use super::*;
        use tests_common::TestProcessEvents;
        use wire_weaver::BlockingEventOut;

        pub struct Server {
            pub strip_effect: Effect,
            pub strip_colour: Rgbw,
            pub strip_period: Period,
            pub strip_brightness: Brightness,
            pub changes: u32,
        }

        impl Server {
            fn changed_strip_effect(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) {
                self.changes += 1;
            }

            fn changed_strip_colour(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) {
                self.changes += 1;
            }

            fn changed_strip_period(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) {
                self.changes += 1;
            }

            fn changed_strip_brightness(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) {
                self.changes += 1;
            }
        }

        impl api_impl::PixelsTestConsts for Server {
            const STRIP_PIXELS: Count<Pixel, u16> = Count::new(30);
            const STRIP_PIXEL_KIND: PixelKind = PixelKind::Rgb;
        }

        pub mod api_impl {
            wire_weaver::ww_codegen!(
                pixels_api :: PixelsTest for super::Server,
                server = true, no_alloc = true, use_async = false,
                method_model = "_=immediate",
                property_model = "_=value_on_changed",
                omit = ["strip.frame"],
            );
        }

        impl TestProcessEvents for Server {
            type Medium = ();

            fn process_request_from<'a>(
                &mut self,
                origin: &wire_weaver::CallContext,
                bytes: &[u8],
                scratch: &'a mut [u8],
                out: &mut impl BlockingEventOut,
                medium: (),
            ) -> Result<&'a [u8], ShrinkWrapError> {
                self.process_request_from(origin, bytes, scratch, out, medium)
            }
        }
    }

    mod std_client {
        use wire_weaver_client::{ClientConfig, Commander, WwClient};

        pub struct StdClient {
            pub cmd: Commander,
        }

        impl WwClient for StdClient {
            fn default_config() -> ClientConfig {
                ClientConfig::default()
            }

            fn try_from_cmd(cmd: Commander) -> Result<Self, wire_weaver_client::Error> {
                Ok(Self { cmd })
            }
        }

        mod api_client {
            wire_weaver::ww_codegen!(
                pixels_api :: PixelsTest for super::StdClient,
                client = "std_client",
            );
        }
    }

    use std_client::StdClient;

    async fn connect(device: &TestDevice) -> StdClient {
        StdClient::config(|c| {
            c.in_process_path(device.path())
                .resolver(tests_common::resolver())
        })
        .connect()
        .await
        .expect("connect")
    }

    fn start_full(path: &str) -> (TestDevice, Arc<Mutex<Strip>>) {
        tracing_subscriber::fmt::try_init().ok();
        let strip = Arc::new(Mutex::new(Strip::default()));
        let device = tests_common::start_device(
            path,
            full_server::Server {
                strip: strip.clone(),
            },
            pixels_api::PIXELS_TEST_FULL_GID,
            pixels_api::PIXELS_TEST_WIRE_VERSION,
            tests_common::api!(full_server::api_impl),
        );
        (device, strip)
    }

    fn start_lite(path: &str) -> TestDevice {
        tracing_subscriber::fmt::try_init().ok();
        tests_common::start_device(
            path,
            lite_server::Server {
                strip_effect: Effect::Off,
                strip_colour: Rgbw::default(),
                strip_period: Period::bounded(3000),
                strip_brightness: Brightness::bounded(50),
                changes: 0,
            },
            pixels_api::PIXELS_TEST_FULL_GID,
            pixels_api::PIXELS_TEST_WIRE_VERSION,
            tests_common::api!(lite_server::api_impl),
        )
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn settings_roundtrip() {
        let (device, strip) = start_full("pixels/settings");
        let client = connect(&device).await;
        // --8<-- [start:settings]
        let s = client.strip();

        s.write_effect(Effect::Breath).write().await.unwrap();
        s.write_colour(Rgbw::new(255, 64, 0, 16))
            .write()
            .await
            .unwrap();
        s.write_period(Period::bounded(1500)).write().await.unwrap();
        s.write_brightness(Brightness::bounded(80))
            .write()
            .await
            .unwrap();
        // --8<-- [end:settings]

        assert_eq!(s.read_effect().read().await.unwrap(), Effect::Breath);
        assert_eq!(
            s.read_colour().read().await.unwrap(),
            Rgbw::new(255, 64, 0, 16)
        );
        assert_eq!(s.read_period().read().await.unwrap().get(), 1500);
        assert_eq!(s.read_brightness().read().await.unwrap().get(), 80);
        assert_eq!(strip.lock().unwrap().period.get(), 1500);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn unsupported_effect_is_refused() {
        let (device, strip) = start_full("pixels/unsupported");
        let client = connect(&device).await;

        client
            .strip()
            .write_effect(Effect::Rainbow)
            .write()
            .await
            .unwrap();
        let r = client.strip().write_effect(Effect::Reactive).write().await;
        assert_eq!(
            r.unwrap_err().common(),
            Some(&CommonErrorOwned::Unsupported)
        );
        assert_eq!(strip.lock().unwrap().effect, Effect::Rainbow);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn consts_describe_the_strip() {
        let (device, _strip) = start_full("pixels/consts");
        let client = connect(&device).await;
        assert_eq!(client.strip().read_PIXELS().read().await.unwrap().get(), 6);
        assert_eq!(
            client.strip().read_PIXEL_KIND().read().await.unwrap(),
            PixelKind::Rgbw
        );
    }

    /// Two frames draw the strip: RGB pixels gain no white, and the strip shows once a frame reaches its last
    /// pixel; a pixel past the end is left out. The device handles a link's messages in order, so a property read
    /// after a frame returns once the device has drawn it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn frames_draw_the_strip() {
        let (device, strip) = start_full("pixels/frames");
        let client = connect(&device).await;
        // --8<-- [start:frame]
        let mut frame = client.strip().frame().await.unwrap();

        let red = Rgb::new(255, 0, 0);
        let white = Rgbw::new(0, 0, 0, 255);
        frame
            .send_owned(FrameOwned {
                first: Index::new(0),
                pixels: FramePixelsOwned::Rgb(MaxLen::new(vec![red; 4]).unwrap()),
            })
            .await
            .unwrap();
        frame.flush().await.unwrap();
        // --8<-- [end:frame]
        client.strip().read_effect().read().await.unwrap();
        assert_eq!(strip.lock().unwrap().frames, 1);
        assert_eq!(strip.lock().unwrap().shown, None);

        frame
            .send_owned(FrameOwned {
                first: Index::new(4),
                pixels: FramePixelsOwned::Rgbw(MaxLen::new(vec![white; 3]).unwrap()),
            })
            .await
            .unwrap();
        frame.flush().await.unwrap();
        client.strip().read_effect().read().await.unwrap();

        let st = strip.lock().unwrap();
        assert_eq!(st.frames, 2);
        let red = Rgbw::from(red);
        assert_eq!(st.shown, Some([red, red, red, red, white, white]));
    }

    /// A strip without a frame buffer still serves its settings, as plain fields; the sink fails locally, known from
    /// the device's introspection data.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn lite_strip_serves_settings_without_frames() {
        let device = start_lite("pixels/lite");
        let client = connect(&device).await;

        client
            .strip()
            .write_effect(Effect::Wave)
            .write()
            .await
            .unwrap();
        assert_eq!(
            client.strip().read_effect().read().await.unwrap(),
            Effect::Wave
        );
        assert_eq!(
            client.strip().read_PIXEL_KIND().read().await.unwrap(),
            PixelKind::Rgb
        );
        assert!(matches!(
            client.strip().frame().await,
            Err(wire_weaver_client::Error::NotImplementedByDevice { .. })
        ));
    }

    #[test]
    fn white_goes_into_every_channel_of_an_rgb_pixel() {
        assert_eq!(Rgbw::new(10, 250, 0, 20).to_rgb(), Rgb::new(30, 255, 20));
        assert_eq!(Rgbw::from(Rgb::new(1, 2, 3)), Rgbw::new(1, 2, 3, 0));
    }

    #[test]
    fn period_and_brightness_bounds() {
        assert!(Period::try_new(99).is_err());
        assert!(Period::try_new(60_001).is_err());
        assert!(Brightness::try_new(101).is_err());
        assert_eq!(Brightness::try_new(100).unwrap().get(), 100);
    }
}
