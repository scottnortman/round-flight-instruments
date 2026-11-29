fn main() {
    println!("RFI_BINDINGS1");
    for p in aircraft_bindings::dcs_stock() {
        print!("{}", p.dcs_manifest().unwrap());
    }
}
