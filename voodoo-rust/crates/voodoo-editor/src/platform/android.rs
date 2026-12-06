use crate::platform::winit_runner::WinitAppRunner;
use android_activity::AndroidApp;
use winit::event_loop::EventLoop;
use winit::platform::android::EventLoopBuilderExtAndroid;

#[unsafe(no_mangle)]
pub fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    let event_loop = EventLoop::builder()
        .with_android_app(app)
        .build()
        .expect("build Android event loop");
    let mut runner = WinitAppRunner::default();
    event_loop.run_app(&mut runner).expect("run Android app");
}
