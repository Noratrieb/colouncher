//! Support for setting the color of razer mice to the currently hovered over color.

use std::sync::mpsc;

use eyre::Context;
use log::{debug, error, info};
use zbus::{Connection, proxy};

#[proxy(
    interface = "razer.devices",
    default_service = "org.razer",
    default_path = "/org/razer"
)]
trait OpenRazerDevices {
    #[zbus(name = "getDevices")]
    fn get_devices(&self) -> zbus::Result<Vec<String>>;
}

#[proxy(interface = "razer.device.misc", default_service = "org.razer")]
trait RazerDeviceMisc {
    #[zbus(name = "getDeviceType")]
    fn get_device_type(&self) -> zbus::Result<String>;
}

#[proxy(
    interface = "razer.device.lighting.chroma",
    default_service = "org.razer"
)]
trait RazerDeviceLightingChroma {
    #[zbus(name = "setStatic")]
    fn set_static(&self, r: u8, g: u8, b: u8) -> zbus::Result<()>;
}

pub enum ColorDeviceMessage {
    // Is it sRGB? who knows!
    SetColor(palette::rgb::Srgb<u8>),
}

pub fn razer_thread(recv_msg: mpsc::Receiver<ColorDeviceMessage>) {
    if let Err(err) = razer_thread_inner(recv_msg) {
        error!("failed to set up razer: {err:?}");
    }
}

pub fn razer_thread_inner(recv_msg: mpsc::Receiver<ColorDeviceMessage>) -> eyre::Result<()> {
    info!("Starting color support for razer devices");

    let conn = zbus::block_on(Connection::session()).wrap_err("connecting to session dbus")?;

    let proxy = zbus::block_on(OpenRazerDevicesProxy::new(&conn)).wrap_err("finding org.razer")?;

    let devices = zbus::block_on(proxy.get_devices()).wrap_err("failed to get devices")?;

    info!("found razer devices: {devices:?}");

    let mut razer_mouse = None;

    for device in devices {
        let device_proxy = zbus::block_on(RazerDeviceMiscProxy::new(
            &conn,
            format!("/org/razer/device/{device}"),
        ))
        .wrap_err_with(|| format!("getting proxy for device {device}"))?;

        let device_type =
            zbus::block_on(device_proxy.get_device_type()).wrap_err("getting device type")?;

        info!("razer device {device}: {device_type}");

        if device_type == "mouse" {
            let chroma_proxy = zbus::block_on(RazerDeviceLightingChromaProxy::new(
                &conn,
                format!("/org/razer/device/{device}"),
            ))
            .wrap_err_with(|| format!("getting chroma proxy for device {device}"))?;

            razer_mouse = Some(chroma_proxy);
            break;
        }
    }

    let Some(razer_mouse) = razer_mouse else {
        info!("Could not find razer mouse");
        return Ok(());
    };

    while let Ok(msg) = recv_msg.recv() {
        match msg {
            ColorDeviceMessage::SetColor(color) => {
                if let Err(err) = zbus::block_on(razer_mouse.set_static(color.red, color.green, color.blue)) {
                    debug!("error setting color: {err}");
                }
            }
        }
    }

    Ok(())
}
