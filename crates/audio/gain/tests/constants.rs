use transit_audio_gain::consts;

#[test]
fn amplitude_factors() {
    assert_eq!(consts::LOG2_TO_DB.to_bits(), 0x40c0_a8c1);
    assert_eq!(consts::DB_TO_LOG2.to_bits(), 0x3e2a_152d);
    assert_eq!(consts::LOG2_TO_DB_F64.to_bits(), 0x4018_1518_24c7_587f);
    assert_eq!(consts::DB_TO_LOG2_F64.to_bits(), 0x3fc5_42a5_a12e_1c5b);
}
