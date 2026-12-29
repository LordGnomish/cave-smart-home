// SPDX-License-Identifier: Apache-2.0
//! The four files in this folder are what a bridge answers in an invented home. This goes through them.

#[test]
fn twelve_lamps_in_four_rooms_one_without_a_room_and_a_plug() {
    let good = |it: &'static str| hue::Answer { bytes: it.as_bytes(), good_connection: true, new_enough: true };
    let (light, device) = (good(include_str!("light.json")), good(include_str!("device.json")));
    let (room, zigbee_connectivity) = (good(include_str!("room.json")), good(include_str!("zigbee_connectivity.json")));
    let home = hue::home(hue::Four { light, device, room, zigbee_connectivity }, 256);
    let shown: Vec<_> = home.lamps.iter().flatten().map(|it| {
        let room = it.room.as_ref().map_or("no room", |it| &it[35..]);
        format!("{}, {room}, {:?}, {:?}, {:?}", it.name.as_ref().unwrap(), it.kind, it.power, it.brightness)
    }).collect();
    assert_eq!(shown, ["Küche Decke, 1, SurelyALamp, On, Some(10000)", "Küche Decke, 1, SurelyALamp, On, Some(10000)",
        "Küche Decke, 1, SurelyALamp, Off, Some(4250)", "Küche Decke, 1, SurelyALamp, On, Some(39)",
        "Lampe am Fenster, 1, Plug, On, None", "Stehlampe, 2, SurelyALamp, On, Some(7126)",
        "Bücherregal, 2, SurelyALamp, Off, Some(3000)", "Sofa, 2, SurelyALamp, On, Some(5512)",
        "Bett links, 3, SurelyALamp, Off, Some(830)", "Bett rechts, 3, SurelyALamp, Off, Some(830)",
        "Schrank, 3, SurelyALamp, Unknown, None", "Masa lambası, 4, SurelyALamp, On, Some(8000)",
        "Kapı, 4, SurelyALamp, Off, Some(10000)", "Gartenhäuschen, no room, SurelyALamp, On, Some(2530)"]);
}
