//! Production animation filename/code catalog from mafia-re game/actors/C_actor.cpp
//! `_anim_info_` (PC global 0x62e488), pinned at
//! 29b65b0e5bcf77f1f36c4fceeaa2b64eb644087c. Source-only data, no native credit.
//! The first word is a filename pointer, not an animation object handle.
use crate::animation_index::AnimationResourceRecord;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimationCatalogEntry {
    pub filename: Option<&'static [u8]>,
    pub code: u32,
}
const fn animation(filename: &'static [u8], code: u32) -> AnimationCatalogEntry {
    AnimationCatalogEntry {
        filename: Some(filename),
        code,
    }
}
pub const ORIGINAL_ANIMATION_CATALOG: &[AnimationCatalogEntry] = &[
    animation(b"breath01a.i3d", 0x0001),
    animation(b"breath01b.i3d", 0x0002),
    animation(b"breath01c.i3d", 0x0003),
    animation(b"breath01d.i3d", 0x0004),
    animation(b"run1.i3d", 0x0005),
    animation(b"walk1.i3d", 0x0006),
    animation(b"back1.i3d", 0x0007),
    animation(b"left1.i3d", 0x0008),
    animation(b"right1.i3d", 0x0009),
    animation(b"turn1.i3d", 0x000a),
    animation(b"strafL1.i3d", 0x000b),
    animation(b"strafR1.i3d", 0x000c),
    animation(b"strafRL1.i3d", 0x000d),
    animation(b"strafRR1.i3d", 0x000e),
    animation(b"runL1.i3d", 0x000f),
    animation(b"runR1.i3d", 0x0010),
    animation(b"walkL1.i3d", 0x0011),
    animation(b"walkR1.i3d", 0x0012),
    animation(b"backL1.i3d", 0x0013),
    animation(b"backR1.i3d", 0x0014),
    animation(b"!plachteni.i3d", 0x0066),
    animation(b"!doskok.i3d", 0x0067),
    animation(b"breath02a.i3d", 0x0201),
    animation(b"breath01b.i3d", 0x0202),
    animation(b"breath02a.i3d", 0x0203),
    animation(b"breath01c.i3d", 0x0204),
    animation(b"run2.i3d", 0x0205),
    animation(b"walk2.i3d", 0x0206),
    animation(b"back2.i3d", 0x0207),
    animation(b"left2.i3d", 0x0208),
    animation(b"right2.i3d", 0x0209),
    animation(b"turn2.i3d", 0x020a),
    animation(b"strafL2.i3d", 0x020b),
    animation(b"strafR2.i3d", 0x020c),
    animation(b"strafRL2.i3d", 0x020d),
    animation(b"strafRR2.i3d", 0x020e),
    animation(b"runL2.i3d", 0x020f),
    animation(b"runR2.i3d", 0x0210),
    animation(b"walkL2.i3d", 0x0211),
    animation(b"walkR2.i3d", 0x0212),
    animation(b"backL2.i3d", 0x0213),
    animation(b"backR2.i3d", 0x0214),
    animation(b"!plachteni.i3d", 0x0266),
    animation(b"!doskok.i3d", 0x0267),
    animation(b"breath03a.i3d", 0x0401),
    animation(b"breath05b.i3d", 0x0402),
    animation(b"breath05c.i3d", 0x0403),
    animation(b"breath05d.i3d", 0x0404),
    animation(b"run3.i3d", 0x0405),
    animation(b"walk3.i3d", 0x0406),
    animation(b"back3.i3d", 0x0407),
    animation(b"left3.i3d", 0x0408),
    animation(b"right3.i3d", 0x0409),
    animation(b"turn3.i3d", 0x040a),
    animation(b"strafL3.i3d", 0x040b),
    animation(b"strafR3.i3d", 0x040c),
    animation(b"strafRL3.i3d", 0x040d),
    animation(b"strafRR3.i3d", 0x040e),
    animation(b"runL3.i3d", 0x040f),
    animation(b"runR3.i3d", 0x0410),
    animation(b"walkL3.i3d", 0x0411),
    animation(b"walkR3.i3d", 0x0412),
    animation(b"backL3.i3d", 0x0413),
    animation(b"backR3.i3d", 0x0414),
    animation(b"!plachteni.i3d", 0x0466),
    animation(b"!doskok.i3d", 0x0467),
    animation(b"breath04a.i3d", 0x0801),
    animation(b"breath05b.i3d", 0x0802),
    animation(b"breath05c.i3d", 0x0803),
    animation(b"breath05d.i3d", 0x0804),
    animation(b"run4.i3d", 0x0805),
    animation(b"walk4.i3d", 0x0806),
    animation(b"back4.i3d", 0x0807),
    animation(b"left4.i3d", 0x0808),
    animation(b"right4.i3d", 0x0809),
    animation(b"turn4.i3d", 0x080a),
    animation(b"strafL4.i3d", 0x080b),
    animation(b"strafR4.i3d", 0x080c),
    animation(b"strafRL4.i3d", 0x080d),
    animation(b"strafRR4.i3d", 0x080e),
    animation(b"runL4.i3d", 0x080f),
    animation(b"runR4.i3d", 0x0810),
    animation(b"walkL4.i3d", 0x0811),
    animation(b"walkR4.i3d", 0x0812),
    animation(b"backL4.i3d", 0x0813),
    animation(b"backR4.i3d", 0x0814),
    animation(b"!plachteni.i3d", 0x0866),
    animation(b"!doskok.i3d", 0x0867),
    animation(b"breath05a.i3d", 0x1001),
    animation(b"breath05b.i3d", 0x1002),
    animation(b"breath05c.i3d", 0x1003),
    animation(b"breath05d.i3d", 0x1004),
    animation(b"run5.i3d", 0x1005),
    animation(b"walk5.i3d", 0x1006),
    animation(b"back5.i3d", 0x1007),
    animation(b"left5.i3d", 0x1008),
    animation(b"right5.i3d", 0x1009),
    animation(b"turn5.i3d", 0x100a),
    animation(b"strafL5.i3d", 0x100b),
    animation(b"strafR5.i3d", 0x100c),
    animation(b"strafRL5.i3d", 0x100d),
    animation(b"strafRR5.i3d", 0x100e),
    animation(b"runL5.i3d", 0x100f),
    animation(b"runR5.i3d", 0x1010),
    animation(b"walkL5.i3d", 0x1011),
    animation(b"walkR5.i3d", 0x1012),
    animation(b"backL5.i3d", 0x1013),
    animation(b"backR5.i3d", 0x1014),
    animation(b"!plachteni.i3d", 0x1066),
    animation(b"!doskok.i3d", 0x1067),
    animation(b"breath06a.i3d", 0x2001),
    animation(b"breath06b.i3d", 0x2002),
    animation(b"breath06c.i3d", 0x2003),
    animation(b"breath06d.i3d", 0x2004),
    animation(b"run6.i3d", 0x2005),
    animation(b"walk6.i3d", 0x2006),
    animation(b"back6.i3d", 0x2007),
    animation(b"turn6.i3d", 0x200a),
    animation(b"left6.i3d", 0x2008),
    animation(b"right6.i3d", 0x2009),
    animation(b"strafL6.i3d", 0x200b),
    animation(b"strafR6.i3d", 0x200c),
    animation(b"strafRL6.i3d", 0x200d),
    animation(b"strafRR6.i3d", 0x200e),
    animation(b"runL6.i3d", 0x200f),
    animation(b"runR6.i3d", 0x2010),
    animation(b"walkL6.i3d", 0x2011),
    animation(b"walkR6.i3d", 0x2012),
    animation(b"backL6.i3d", 0x2013),
    animation(b"backR6.i3d", 0x2014),
    animation(b"!plachteni.i3d", 0x2066),
    animation(b"!doskok.i3d", 0x2067),
    animation(b"breath07a.i3d", 0x4001),
    animation(b"breath07b.i3d", 0x4002),
    animation(b"breath07c.i3d", 0x4003),
    animation(b"breath07d.i3d", 0x4004),
    animation(b"run7.i3d", 0x4005),
    animation(b"walk7.i3d", 0x4006),
    animation(b"back7.i3d", 0x4007),
    animation(b"left7.i3d", 0x4008),
    animation(b"right7.i3d", 0x4009),
    animation(b"turn7.i3d", 0x400a),
    animation(b"strafL7.i3d", 0x400b),
    animation(b"strafR7.i3d", 0x400c),
    animation(b"strafRL7.i3d", 0x400d),
    animation(b"strafRR7.i3d", 0x400e),
    animation(b"runL7.i3d", 0x400f),
    animation(b"runR7.i3d", 0x4010),
    animation(b"walkL7.i3d", 0x4011),
    animation(b"walkR7.i3d", 0x4012),
    animation(b"backL7.i3d", 0x4013),
    animation(b"backR7.i3d", 0x4014),
    animation(b"!plachteni.i3d", 0x4066),
    animation(b"!doskok.i3d", 0x4067),
    animation(b"breath08a.i3d", 0x8001),
    animation(b"breath08b.i3d", 0x8002),
    animation(b"breath08c.i3d", 0x8003),
    animation(b"breath08d.i3d", 0x8004),
    animation(b"run8.i3d", 0x8005),
    animation(b"walk8.i3d", 0x8006),
    animation(b"back8.i3d", 0x8007),
    animation(b"left8.i3d", 0x8008),
    animation(b"right8.i3d", 0x8009),
    animation(b"turn8.i3d", 0x800a),
    animation(b"strafL8.i3d", 0x800b),
    animation(b"strafR8.i3d", 0x800c),
    animation(b"strafRL8.i3d", 0x800d),
    animation(b"strafRR8.i3d", 0x800e),
    animation(b"runL8.i3d", 0x800f),
    animation(b"runR8.i3d", 0x8010),
    animation(b"walkL8.i3d", 0x8011),
    animation(b"walkR8.i3d", 0x8012),
    animation(b"backL8.i3d", 0x8013),
    animation(b"backR8.i3d", 0x8014),
    animation(b"!plachteni.i3d", 0x8066),
    animation(b"!doskok.i3d", 0x8067),
    animation(b"jump1.i3d", 0x005f),
    animation(b"jumpR?1.i3d", 0x0060),
    animation(b"jumpstat?.i3d", 0x0061),
    animation(b"jumpL1.i3d", 0x0062),
    animation(b"jumpR1.i3d", 0x0063),
    animation(b"jumpL3.i3d", 0x0064),
    animation(b"jumpR3.i3d", 0x0065),
    animation(b"na bednu 06m.i3d", 0x0068),
    animation(b"na bednu 1m.i3d", 0x0069),
    animation(b"hod vrchem hod.i3d", 0x00a3),
    animation(b"sbirani zezemne.i3d", 0x00a4),
    animation(b"sbirani zurovne.i3d", 0x00a5),
    animation(b"sbirani zvrchu.i3d", 0x00a6),
    animation(b"NoseniMrtvolyTomNahozeni.i3d", 0x00a7),
    animation(b"NoseniMrtvolyTomShozeni.i3d", 0x00a8),
    animation(b"boj basb z LH.i3d", 0x00a9),
    animation(b"boj basb z LS.i3d", 0x00aa),
    animation(b"boj basb z RS.i3d", 0x00ab),
    animation(b"boj basb z RH.i3d", 0x00ac),
    animation(b"boj basb z RS.i3d", 0x00ad),
    animation(b"boj HPT basb LH.i3d", 0x00ae),
    animation(b"boj HPT basb LS.i3d", 0x00af),
    animation(b"boj HPT basb RH.i3d", 0x00b0),
    animation(b"boj HPT basb RS.i3d", 0x00b1),
    animation(b"boj nuz bod.i3d", 0x00b2),
    animation(b"boj nuz sek01.i3d", 0x00b4),
    animation(b"boj nuz sek02.i3d", 0x00b3),
    animation(b"boj nuz kombo.i3d", 0x00b5),
    animation(b"boj HPT nuz bod.i3d", 0x00b6),
    animation(b"boj HPT nuz sek01.i3d", 0x00b8),
    animation(b"boj HPT nuz sek02.i3d", 0x00b7),
    animation(b"boj box L direct.i3d", 0x00b9),
    animation(b"boj box R hak hlava.i3d", 0x00ba),
    animation(b"boj box L hak hlava.i3d", 0x00bb),
    animation(b"boj box L hak spodek.i3d", 0x00bc),
    animation(b"boj box R hak spodek.i3d", 0x00bd),
    animation(b"boj box kombo.i3d", 0x00be),
    animation(b"boj HPT box L direct.i3d", 0x00bf),
    animation(b"boj HPT box R hak hlava.i3d", 0x00c0),
    animation(b"boj HPT box L hak hlava.i3d", 0x00c1),
    animation(b"boj HPT box L hak spodek.i3d", 0x00c2),
    animation(b"boj HPT box R hak spodek.i3d", 0x00c3),
    animation(b"enm roh stoj stat L.i3d", 0x004e),
    animation(b"enm roh pis stoj stat L.i3d", 0x024e),
    animation(b"enm roh puska stoj stat L.i3d", 0x044e),
    animation(b"enm roh puska stoj stat L.i3d", 0x084e),
    animation(b"enm roh puska stoj stat L.i3d", 0x104e),
    animation(b"enm roh drep stat L.i3d", 0x204e),
    animation(b"enm roh pis drep stat L.i3d", 0x404e),
    animation(b"enm roh puska drep stat L.i3d", 0x804e),
    animation(b"enm roh stoj stat R.i3d", 0x004f),
    animation(b"enm roh pis stoj stat L.i3d", 0x024f),
    animation(b"enm roh puska stoj stat R.i3d", 0x044f),
    animation(b"enm roh puska stoj stat R.i3d", 0x084f),
    animation(b"enm roh puska stoj stat R.i3d", 0x104f),
    animation(b"enm roh drep stat R.i3d", 0x204f),
    animation(b"enm roh pis drep stat R.i3d", 0x404f),
    animation(b"enm roh puska drep stat R.i3d", 0x804f),
    animation(b"enm roh stoj nahl L.i3d", 0x0050),
    animation(b"enm roh pis stoj nahl L.i3d", 0x0250),
    animation(b"enm roh puska stoj nahl L.i3d", 0x0450),
    animation(b"enm roh puska stoj nahl L.i3d", 0x0850),
    animation(b"enm roh puska stoj nahl L.i3d", 0x1050),
    animation(b"enm roh drep nahl L.i3d", 0x2050),
    animation(b"enm roh pis drep nahl L.i3d", 0x4050),
    animation(b"enm roh puska drep nahl L.i3d", 0x8050),
    animation(b"enm roh stoj nahl R.i3d", 0x0051),
    animation(b"enm roh pis stoj nahl R.i3d", 0x0251),
    animation(b"enm roh puska stoj nahl R.i3d", 0x0451),
    animation(b"enm roh puska stoj nahl R.i3d", 0x0851),
    animation(b"enm roh puska stoj nahl R.i3d", 0x1051),
    animation(b"enm roh drep nahl R.i3d", 0x2051),
    animation(b"enm roh pis drep nahl R.i3d", 0x4051),
    animation(b"enm roh puska drep nahl R.i3d", 0x8051),
    animation(b"enm roh drep nahl T.i3d", 0x2052),
    animation(b"enm roh pis drep nahl T.i3d", 0x4052),
    animation(b"enm roh puska drep nahl T.i3d", 0x8052),
    animation(b"enm roh pis stoj fire01 L.i3d", 0x0253),
    animation(b"enm roh brok stoj fire01 L.i3d", 0x0853),
    animation(b"enm roh sap stoj fire01 L.i3d", 0x0854),
    animation(b"enm roh brok stoj fire01 L.i3d", 0x1053),
    animation(b"enm roh sap stoj fire01 L.i3d", 0x1054),
    animation(b"enm roh pis drep fire01 L.i3d", 0x4053),
    animation(b"enm roh puska drep fire01 L.i3d", 0x8053),
    animation(b"enm roh pis stoj fire01 R.i3d", 0x0255),
    animation(b"enm roh brok stoj fire01 R.i3d", 0x0855),
    animation(b"enm roh sap stoj fire01 R.i3d", 0x0856),
    animation(b"enm roh brok stoj fire01 R.i3d", 0x1055),
    animation(b"enm roh sap stoj fire01 R.i3d", 0x1056),
    animation(b"enm roh pis drep fire01 R.i3d", 0x4055),
    animation(b"enm roh puska drep fire01 R.i3d", 0x8055),
    animation(b"enm roh pis drep fire01 T.i3d", 0x4057),
    animation(b"enm roh puska drep fire01 T.i3d", 0x8057),
    animation(b"enm roh pis stoj fire02 L.i3d", 0x0258),
    animation(b"enm roh brok stoj fire02 L.i3d", 0x0858),
    animation(b"enm roh sap stoj fire02 L.i3d", 0x0859),
    animation(b"enm roh brok stoj fire02 L.i3d", 0x1058),
    animation(b"enm roh sap stoj fire02 L.i3d", 0x1059),
    animation(b"enm roh pis drep fire02 L.i3d", 0x4058),
    animation(b"enm roh puska drep fire02 L.i3d", 0x8058),
    animation(b"enm roh pis stoj fire02 R.i3d", 0x025a),
    animation(b"enm roh brok stoj fire02 R.i3d", 0x085a),
    animation(b"enm roh sap stoj fire02 R.i3d", 0x085b),
    animation(b"enm roh brok stoj fire02 R.i3d", 0x105a),
    animation(b"enm roh sap stoj fire02 R.i3d", 0x105b),
    animation(b"enm roh pis drep fire02 R.i3d", 0x405a),
    animation(b"enm roh puska drep fire02 R.i3d", 0x805a),
    animation(b"enm roh pis drep fire02 T.i3d", 0x405c),
    animation(b"enm roh puska drep fire02 T.i3d", 0x805c),
    animation(b"smrt pad dozadu.I3D", 0x006a),
    animation(b"smrt pad vlevo.I3D", 0x006b),
    animation(b"smrt pad vpravo.I3D", 0x006c),
    animation(b"smrt pad end A.I3D", 0x006d),
    animation(b"smrt pad end B.I3D", 0x006e),
    animation(b"smrt pad end vstavani.I3D", 0x006f),
    animation(b"smrt pad dopredu A.i3d", 0x0070),
    animation(b"smrt pad dopredu B.i3d", 0x0071),
    animation(b"smrt pad dopredu C.i3d", 0x0072),
    animation(b"smrt stoj zada A.I3D", 0x0083),
    animation(b"smrt stoj zada B.I3D", 0x0084),
    animation(b"smrt stoj zada C.I3D", 0x0085),
    animation(b"smrt stoj bricho A.i3d", 0x0086),
    animation(b"smrt stoj bricho B.I3D", 0x0087),
    animation(b"smrt stoj bricho C.I3D", 0x0088),
    animation(b"smrt stoj hlava zezadu.i3d", 0x0089),
    animation(b"smrt stoj hlava zepredu.I3D", 0x008a),
    animation(b"smrt stoj hlava otocka.i3d", 0x008b),
    animation(b"smrt drep zada A.I3D", 0x008c),
    animation(b"smrt drep zada B.I3D", 0x008d),
    animation(b"smrt drep bricho A.I3D", 0x008e),
    animation(b"smrt drep bricho B.I3D", 0x008f),
    animation(b"smrt drep hlava zezadu.I3D", 0x0090),
    animation(b"smrt drep hlava zepredu.I3D", 0x0091),
    animation(b"smrt drep hlava otocka.I3D", 0x0092),
    animation(b"smrt stoj bricho T pad.I3D", 0x0093),
    animation(b"smrt stoj bricho T plazeni.I3D", 0x0094),
    animation(b"smrt stoj bricho T stativ.I3D", 0x0095),
    animation(b"smrt stoj bricho T end.I3D", 0x0096),
    animation(b"smrt stoj zada T pad.I3D", 0x0097),
    animation(b"smrt stoj zada T plazeni.I3D", 0x0098),
    animation(b"smrt stoj zada T stativ.I3D", 0x0099),
    animation(b"smrt stoj zada T end.I3D", 0x009a),
    animation(b"smrt drep bricho T pad.I3D", 0x009b),
    animation(b"smrt drep bricho T plazeni.I3D", 0x009c),
    animation(b"smrt drep bricho T stativ.I3D", 0x009d),
    animation(b"smrt drep bricho T end.I3D", 0x009e),
    animation(b"smrt drep zada T pad.I3D", 0x009f),
    animation(b"smrt drep zada T plazeni.I3D", 0x00a0),
    animation(b"smrt drep zada T stativ.I3D", 0x00a1),
    animation(b"smrt drep zada T end.I3D", 0x00a2),
    animation(b"zasah Sm rameno FR.i3d", 0x00c4),
    animation(b"zasah Sm rameno BR.i3d", 0x00c5),
    animation(b"zasah Sm rameno FL.i3d", 0x00c6),
    animation(b"zasah Sm rameno BL.i3d", 0x00c7),
    animation(b"zasah Sm noha R.i3d", 0x00c8),
    animation(b"zasah Sm noha L.i3d", 0x00c9),
    animation(b"zasah Sm bricho.i3d", 0x00ca),
    animation(b"zasah Sm zada.i3d", 0x00cb),
    animation(b"zasah Sm hlava F.i3d", 0x00cc),
    animation(b"zasah Sm hlava B.i3d", 0x00cd),
    animation(b"zasah Lg rameno FR.i3d", 0x00ce),
    animation(b"zasah Lg rameno BR.i3d", 0x00cf),
    animation(b"zasah Lg rameno FL.i3d", 0x00d0),
    animation(b"zasah Lg rameno BL.i3d", 0x00d1),
    animation(b"zasah Lg noha R.i3d", 0x00d2),
    animation(b"zasah Lg noha L.i3d", 0x00d3),
    animation(b"zasah Lg hlava F.i3d", 0x00cc),
    animation(b"zasah Lg hlava B.i3d", 0x00cd),
    animation(b"zasah Drep rameno FR.i3d", 0x00d6),
    animation(b"zasah Drep rameno BR.i3d", 0x00d7),
    animation(b"zasah Drep rameno FL.i3d", 0x00d8),
    animation(b"zasah Drep rameno BL.i3d", 0x00d9),
    animation(b"zasah Drep noha R.i3d", 0x00da),
    animation(b"zasah Drep noha L.i3d", 0x00db),
    animation(b"zasah Drep bricho.i3d", 0x00dc),
    animation(b"zasah Drep zada.i3d", 0x00dd),
    animation(b"zasah Sm Drep hlava F.i3d", 0x00de),
    animation(b"zasah Sm Drep hlava B.i3d", 0x00df),
    animation(b"zasah Lg Drep hlava F.i3d", 0x00e0),
    animation(b"zasah Lg Drep hlava B.i3d", 0x00e1),
    animation(b"zasah HPT nogunF.i3d", 0x00e2),
    animation(b"zasah HPT nogunB.i3d", 0x00e3),
    animation(b"zasah HPT pistol1F.i3d", 0x00e4),
    animation(b"zasah HPT pistol1B.i3d", 0x00e5),
    animation(b"zasah HPT puska1F.i3d", 0x00e6),
    animation(b"zasah HPT puska1B.i3d", 0x00e7),
    animation(b"zasah HPT sapikF.i3d", 0x00e8),
    animation(b"zasah HPT sapikB.i3d", 0x00e9),
    animation(b"zasah HPT puska2F.i3d", 0x00ea),
    animation(b"zasah HPT puska2B.i3d", 0x00eb),
    animation(b"boj zasah hl D.i3d", 0x00ec),
    animation(b"boj zasah hl L.i3d", 0x00ed),
    animation(b"boj zasah hl R.i3d", 0x00ee),
    animation(b"boj zasah br L.i3d", 0x00ef),
    animation(b"boj zasah br R.i3d", 0x00f0),
    animation(b"boj box rozkrok.i3d", 0x00f1),
    animation(b"boj zasah rozkrok sm.i3d", 0x00f2),
    animation(b"boj box hlavicka.i3d", 0x00f3),
    animation(b"boj zasah hlavicka.i3d", 0x00f4),
    animation(b"KradeniAuta01.i3d", 0x00f5),
    animation(b"AutoRidicStativ.i3d", 0x00f6),
    animation(b"FormuleStativ.i3d", 0x00f7),
    animation(b"AutoSpolStativ.i3d", 0x00f8),
    animation(b"AutoRidicVolant.i3d", 0x00f9),
    animation(b"FormuleVolant.i3d", 0x00fa),
    animation(b"Auto fire01 L On.i3d", 0x00fb),
    animation(b"Auto fire01 L Off.i3d", 0x00fc),
    animation(b"Auto fire01 L.i3d", 0x00fd),
    animation(b"Auto fire01 R On.i3d", 0x00fe),
    animation(b"Auto fire01 R Off.i3d", 0x00ff),
    animation(b"Auto fire01 R.i3d", 0x0100),
    animation(b"Auto fire02 L On.i3d", 0x0101),
    animation(b"Auto fire02 L Off.i3d", 0x0102),
    animation(b"Auto fire02 L.i3d", 0x0103),
    animation(b"Auto fire02 R On.i3d", 0x0104),
    animation(b"Auto fire02 R Off.i3d", 0x0105),
    animation(b"Auto fire02 R.i3d", 0x0106),
    animation(b"Auto fire03 On.i3d", 0x0107),
    animation(b"Auto fire03 Off.i3d", 0x0108),
    animation(b"Auto fire03 L.i3d", 0x0109),
    animation(b"smrt auto ridic01.i3d", 0x010a),
    animation(b"smrt auto spol IN01.i3d", 0x010b),
    animation(b"smrt auto spol IN02.i3d", 0x010c),
    animation(b"smrt auto spol OutL.i3d", 0x010d),
    animation(b"smrt auto spol OutR.i3d", 0x010e),
    animation(b"AutoSmNas FL.i3d", 0x010f),
    animation(b"AutoSmNas FR.i3d", 0x0110),
    animation(b"AutoSmNas BL.i3d", 0x0111),
    animation(b"AutoSmNas BR.i3d", 0x0112),
    animation(b"AutoBigNas FL.i3d", 0x0113),
    animation(b"AutoBigNas FR.i3d", 0x0114),
    animation(b"AutoBigNas BL.i3d", 0x0115),
    animation(b"AutoBigNas BR.i3d", 0x0116),
    animation(b"AutoSmVys FL.i3d", 0x011f),
    animation(b"AutoSmVys FR.i3d", 0x0120),
    animation(b"AutoSmVys BL.i3d", 0x0121),
    animation(b"AutoSmVys BR.i3d", 0x0122),
    animation(b"AutoBigVys FL.i3d", 0x0123),
    animation(b"AutoBigVys FR.i3d", 0x0124),
    animation(b"AutoBigVys BL.i3d", 0x0125),
    animation(b"AutoBigVys BR.i3d", 0x0126),
    animation(b"Auto lezeni z vraku.i3d", 0x012f),
    animation(b"AutoPrelezLtoR.i3d", 0x0130),
    animation(b"AutoPrelezRtoL.i3d", 0x0131),
    animation(b"VyhozManFrontL.i3d", 0x0132),
    animation(b"VyhozManBackL.i3d", 0x0133),
    animation(b"VyhozFrontL.i3d", 0x0134),
    animation(b"VyhozFrontR.i3d", 0x0135),
    animation(b"VyhozBackL.i3d", 0x0136),
    animation(b"VyhozBackR.i3d", 0x0137),
    animation(b"VyhozMrtFrontL.i3d", 0x0138),
    animation(b"VyhozMrtFrontR.i3d", 0x0139),
    animation(b"VyhozMrtBackL.i3d", 0x013a),
    animation(b"VyhozMrtBackR.i3d", 0x013b),
    animation(b"FormuleNastupL.i3d", 0x013c),
    animation(b"FormuleVystupL.i3d", 0x013d),
    animation(b"FormuleNastupR.i3d", 0x013e),
    animation(b"FormuleVystupR.i3d", 0x013f),
    animation(b"salina nastup.i3d", 0x0140),
    animation(b"salina vystup.i3d", 0x0141),
    animation(b"enm klid alarm L.i3d", 0x0073),
    animation(b"enm klid alarm R.i3d", 0x0074),
    animation(b"enm klid alarm F.i3d", 0x0075),
    animation(b"enm klid alarm 180.i3d", 0x0076),
    animation(b"enm klid puska alarm L.i3d", 0x007b),
    animation(b"enm klid puska alarm R.i3d", 0x007c),
    animation(b"enm klid puska alarm F.i3d", 0x007d),
    animation(b"enm klid puska alarm 180.i3d", 0x007e),
    animation(b"enm klid sapik alarm L.i3d", 0x007f),
    animation(b"enm klid sapik alarm R.i3d", 0x0080),
    animation(b"enm klid sapik alarm F.i3d", 0x0081),
    animation(b"enm klid sapik alarm 180.i3d", 0x0082),
    animation(b"Uskok Right Front.I3D", 0x0142),
    animation(b"Uskok Left Front.I3D", 0x0143),
    animation(b"Uskok Left Back.I3D", 0x0144),
    animation(b"Uskok Right Back.I3D", 0x0145),
    animation(b"Uskok Front Left.I3D", 0x0146),
    animation(b"Uskok Back Left.I3D", 0x0147),
    animation(b"Uskok Back Right.I3D", 0x0148),
    animation(b"Uskok Front Right.I3D", 0x0149),
    animation(b"x panika drep dolu.i3d", 0x014a),
    animation(b"x panika drep stativ.i3d", 0x014b),
    animation(b"x panika drep nahoru.i3d", 0x014c),
    animation(b"x panika na4 dolu.i3d", 0x014d),
    animation(b"x panika na4 stativ.i3d", 0x014e),
    animation(b"x panika na4 nahoru.i3d", 0x014f),
    animation(b"x panika leh dolu.i3d", 0x0150),
    animation(b"x panika leh stativ.i3d", 0x0151),
    animation(b"x panika leh nahoru.i3d", 0x0152),
    animation(b"enm klid stat A.i3d", 0x0015),
    animation(b"enm klid stat B.i3d", 0x0016),
    animation(b"enm klid stat C.i3d", 0x0017),
    animation(b"enm klid walk.i3d", 0x0018),
    animation(b"enm klid back.i3d", 0x0019),
    animation(b"enm klid left.i3d", 0x001a),
    animation(b"enm klid right.i3d", 0x001b),
    animation(b"enm klid strafL.i3d", 0x001c),
    animation(b"enm klid strafR.i3d", 0x001d),
    animation(b"enm klid walkL.i3d", 0x001e),
    animation(b"enm klid walkR.i3d", 0x001f),
    animation(b"enm klid backL.i3d", 0x0020),
    animation(b"enm klid backR.i3d", 0x0021),
    animation(b"enm klid puska stat A.i3d", 0x0415),
    animation(b"enm klid puska stat B.i3d", 0x0416),
    animation(b"enm klid puska stat C.i3d", 0x0417),
    animation(b"enm klid puska walk.i3d", 0x0418),
    animation(b"enm klid puska back.i3d", 0x0419),
    animation(b"enm klid puska left.i3d", 0x041a),
    animation(b"enm klid puska right.i3d", 0x041b),
    animation(b"enm klid puska strafL.i3d", 0x041c),
    animation(b"enm klid puska strafR.i3d", 0x041d),
    animation(b"enm klid puska walkL.i3d", 0x041e),
    animation(b"enm klid puska walkR.i3d", 0x041f),
    animation(b"enm klid puska backL.i3d", 0x0420),
    animation(b"enm klid puska backR.i3d", 0x0421),
    animation(b"enm klid sapik stat A.i3d", 0x0815),
    animation(b"enm klid sapik stat B.i3d", 0x0816),
    animation(b"enm klid sapik stat C.i3d", 0x0817),
    animation(b"enm klid sapik walk.i3d", 0x0818),
    animation(b"enm klid sapik back.i3d", 0x0819),
    animation(b"enm klid sapik left.i3d", 0x081a),
    animation(b"enm klid sapik right.i3d", 0x081b),
    animation(b"enm klid sapik strafL.i3d", 0x081c),
    animation(b"enm klid sapik strafR.i3d", 0x081d),
    animation(b"enm klid sapik walkL.i3d", 0x081e),
    animation(b"enm klid sapik walkR.i3d", 0x081f),
    animation(b"enm klid sapik backL.i3d", 0x0820),
    animation(b"enm klid sapik backR.i3d", 0x0821),
    animation(b"enm streh pis stat A.i3d", 0x0222),
    animation(b"enm streh pis stat B.i3d", 0x0223),
    animation(b"enm streh pis stat C.i3d", 0x0224),
    animation(b"enm streh pis walk.i3d", 0x0225),
    animation(b"enm streh pis back.i3d", 0x0226),
    animation(b"enm streh pis left.i3d", 0x0227),
    animation(b"enm streh pis right.i3d", 0x0228),
    animation(b"enm streh pis strafL.i3d", 0x0229),
    animation(b"enm streh pis strafR.i3d", 0x022a),
    animation(b"enm streh pis walkL.i3d", 0x022b),
    animation(b"enm streh pis walkR.i3d", 0x022c),
    animation(b"enm streh pis backL.i3d", 0x022d),
    animation(b"enm streh pis backR.i3d", 0x022e),
    animation(b"enm streh puska stat A.i3d", 0x0422),
    animation(b"enm streh puska stat B.i3d", 0x0423),
    animation(b"enm streh puska stat C.i3d", 0x0424),
    animation(b"enm streh puska walk.i3d", 0x0425),
    animation(b"enm streh puska back.i3d", 0x0426),
    animation(b"enm streh puska left.i3d", 0x0427),
    animation(b"enm streh puska right.i3d", 0x0428),
    animation(b"enm streh puska strafL.i3d", 0x0429),
    animation(b"enm streh puska strafR.i3d", 0x042a),
    animation(b"enm streh puska walkL.i3d", 0x042b),
    animation(b"enm streh puska walkR.i3d", 0x042c),
    animation(b"enm streh puska backL.i3d", 0x042d),
    animation(b"enm streh puska backR.i3d", 0x042e),
    animation(b"enm streh sapik stat A.i3d", 0x0822),
    animation(b"enm streh sapik stat B.i3d", 0x0823),
    animation(b"enm streh sapik stat C.i3d", 0x0824),
    animation(b"enm streh sapik walk.i3d", 0x0825),
    animation(b"enm streh sapik back.i3d", 0x0826),
    animation(b"enm streh sapik left.i3d", 0x0827),
    animation(b"enm streh sapik right.i3d", 0x0828),
    animation(b"enm streh sapik strafL.i3d", 0x0829),
    animation(b"enm streh sapik strafR.i3d", 0x082a),
    animation(b"enm streh sapik walkL.i3d", 0x082b),
    animation(b"enm streh sapik walkR.i3d", 0x082c),
    animation(b"enm streh sapik backL.i3d", 0x082d),
    animation(b"enm streh sapik backR.i3d", 0x082e),
    animation(b"panika leknuti01L.i3d", 0x002f),
    animation(b"panika leknuti01R.i3d", 0x0030),
    animation(b"panika leknuti01F.i3d", 0x0031),
    animation(b"panika leknuti01B.i3d", 0x0032),
    animation(b"panika leknuti02L.i3d", 0x0033),
    animation(b"panika leknuti02R.i3d", 0x0034),
    animation(b"panika leknuti02F.i3d", 0x0035),
    animation(b"panika leknuti02B.i3d", 0x0036),
    animation(b"panika stoj stativ01a.i3d", 0x0037),
    animation(b"panika stoj stativ01b.i3d", 0x0038),
    animation(b"panika stoj stativ01c.i3d", 0x0039),
    animation(b"panika stoj stativ02a.i3d", 0x003a),
    animation(b"panika stoj stativ02b.i3d", 0x003b),
    animation(b"panika stoj stativ02c.i3d", 0x003c),
    animation(b"x panika drep dolu.i3d", 0x003d),
    animation(b"x panika drep stativ.i3d", 0x003e),
    animation(b"x panika drep nahoru.i3d", 0x003f),
    animation(b"x panika na4 dolu.i3d", 0x0040),
    animation(b"x panika na4 stativ.i3d", 0x0041),
    animation(b"x panika na4 nahoru.i3d", 0x0042),
    animation(b"x panika leh dolu.i3d", 0x0043),
    animation(b"x panika leh stativ.i3d", 0x0044),
    animation(b"x panika leh nahoru.i3d", 0x0045),
    animation(b"panika run01a.i3d", 0x0046),
    animation(b"panika run01b.i3d", 0x0047),
    animation(b"panika run03a.i3d", 0x0048),
    animation(b"panika run03b.i3d", 0x0049),
    animation(b"panika run02a.i3d", 0x004a),
    animation(b"panika run02b.i3d", 0x004b),
    animation(b"panika rozhlizeni01.i3d", 0x004c),
    animation(b"panika rozhlizeni02.i3d", 0x004d),
    animation(b"pumpar.i3d", 0x0153),
    animation(b"pumpar hadice.i3d", 0x0154),
    AnimationCatalogEntry {
        filename: None,
        code: 0xffff,
    },
];

#[derive(Debug, PartialEq, Eq)]
pub enum AnimationCatalogError<E> {
    Identity(E),
    NullFilenameIdentity { index: usize },
}
/// Obtain genuine identities of retained NUL-terminated filename storage from
/// its owner. Callback bytes omit the terminal NUL; the owner must append it
/// and retain that storage while the bound catalog is used.
/// Neither a constant dummy handle nor an asset-object identity is substituted.
/// The code-only sentinel remains last and has the original null resource word.
pub fn bind_original_animation_catalog<E>(
    mut filename_identity: impl FnMut(&'static [u8]) -> Result<u32, E>,
) -> Result<Vec<AnimationResourceRecord>, AnimationCatalogError<E>> {
    ORIGINAL_ANIMATION_CATALOG
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let resource_identity = match entry.filename {
                Some(filename) => {
                    let identity =
                        filename_identity(filename).map_err(AnimationCatalogError::Identity)?;
                    if identity == 0 {
                        return Err(AnimationCatalogError::NullFilenameIdentity { index });
                    }
                    identity
                }
                None => 0,
            };
            Ok(AnimationResourceRecord {
                resource_identity,
                code: entry.code,
            })
        })
        .collect()
}

#[derive(Debug)]
pub enum OriginalAnimationIndexError<E> {
    Catalog(AnimationCatalogError<E>),
    Index(crate::animation_index::AnimationIndexError<E>),
}
/// Bind the source catalog and feed its original order/sentinel directly into
/// the existing index constructor. Filename and allocation owners are explicit.
pub fn init_original_animation_index<B: crate::animation_index::AnimationIndexBackend + ?Sized>(
    state: &mut crate::animation_index::AnimationIndexState,
    filename_identity: impl FnMut(&'static [u8]) -> Result<u32, B::Error>,
    backend: &mut B,
) -> Result<(), OriginalAnimationIndexError<B::Error>> {
    let records = bind_original_animation_catalog(filename_identity)
        .map_err(OriginalAnimationIndexError::Catalog)?;
    state
        .init_anim_index(&records, backend)
        .map_err(OriginalAnimationIndexError::Index)
}

/// `_anim_info_[index].name` for a non-negative catalog index; returns `None`
/// for negative indices, out-of-range indices, or the `0xffff` sentinel.
pub fn original_anim_info_name(index: i32) -> Option<&'static [u8]> {
    usize::try_from(index)
        .ok()
        .and_then(|i| ORIGINAL_ANIMATION_CATALOG.get(i))
        .and_then(|entry| entry.filename)
}

/// Session-owned projection of Game's process-start `_anim_index_`
/// (`InitAnimIndex` GAME `0x4086b0` at `Main.cpp:1168`, `GetAnimIndex` GAME
/// `0x408760`), built once from [`ORIGINAL_ANIMATION_CATALOG`] (`_anim_info_`,
/// GAME `0x62e488`). Survives mission close like native process globals; freed
/// only when the session drops (native cleanup `GAME 0x408750`, mafia-re
/// `DoneAnimIndex`, original name unknown, runs at process exit).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OriginalAnimationIndex {
    count: u32,
    table: crate::player_control::AnimationIndexTable,
}

impl OriginalAnimationIndex {
    /// Runs `InitAnimIndex` (`GAME 0x4086b0`) over [`ORIGINAL_ANIMATION_CATALOG`].
    pub fn init_original() -> Self {
        struct SessionAnimIndexBackend;
        impl crate::animation_index::AnimationIndexBackend for SessionAnimIndexBackend {
            type Error = &'static str;
            fn allocate(&mut self, bytes: u32) -> Result<u32, Self::Error> {
                if bytes == 0 {
                    return Err("zero-byte animation index allocation");
                }
                Ok(0x10000)
            }
            fn release(&mut self, _pointer_identity: u32) -> Result<(), Self::Error> {
                Ok(())
            }
        }
        let mut state = crate::animation_index::AnimationIndexState::from_existing_globals(0, 0);
        // `init_anim_index` ignores `resource_identity` (scanning `code` only);
        // these opaque nonzero ids satisfy `bind_original_animation_catalog`
        // without leaking outside this constructor.
        let mut identity = 0x20000u32;
        init_original_animation_index(
            &mut state,
            |_| {
                identity += 4;
                Ok(identity)
            },
            &mut SessionAnimIndexBackend,
        )
        .expect("static ORIGINAL_ANIMATION_CATALOG initializes _anim_index_");
        let count = state.count();
        let table = state
            .table()
            .expect("initialized _anim_index_ yields AnimationIndexTable");
        Self { count, table }
    }

    /// `GetAnimIndex(code)` (`GAME 0x408760`): returns the `_anim_info_` index,
    /// or `-1` when `code` is absent.
    pub fn get_anim_index(&self, code: u32) -> i32 {
        self.table.get_anim_index(code)
    }

    /// `GetAnimIndex(code)` followed by `_anim_info_[index].name` when `index > -1`.
    pub fn anim_name(&self, code: u32) -> Option<(i32, &'static [u8])> {
        let index = self.get_anim_index(code);
        let name = original_anim_info_name(index)?;
        Some((index, name))
    }

    pub fn table(&self) -> &crate::player_control::AnimationIndexTable {
        &self.table
    }

    pub fn count(&self) -> u32 {
        self.count
    }
}

/// Game-global animation preload latch for NOANIMPRELOAD (mafia-re 113b5b6
/// game/mission/C_program.cpp:6766, C_game::SetAnimPreload GAME 0x47b690).
/// C_game::Init stores true (game.cpp:318); NOANIMPRELOAD clears it with
/// `SetAnimPreload(false)`. No overlay entry; rides Process 0x6d3b0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimationPreloadState {
    enabled: bool,
}
impl Default for AnimationPreloadState {
    fn default() -> Self {
        Self { enabled: true }
    }
}
impl AnimationPreloadState {
    pub fn enabled(self) -> bool {
        self.enabled
    }
    /// Original `SetAnimPreload(false)` store for NOANIMPRELOAD.
    pub fn disable(&mut self) {
        self.enabled = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_order_duplicates_and_code_only_sentinel_are_retained() {
        assert_eq!(ORIGINAL_ANIMATION_CATALOG.len(), 577);
        assert_eq!(
            ORIGINAL_ANIMATION_CATALOG[0],
            AnimationCatalogEntry {
                filename: Some(b"breath01a.i3d"),
                code: 1,
            }
        );
        let last = ORIGINAL_ANIMATION_CATALOG.last().unwrap();
        assert_eq!(
            *last,
            AnimationCatalogEntry {
                filename: None,
                code: 0xffff
            }
        );
        assert!(ORIGINAL_ANIMATION_CATALOG[..577 - 1]
            .iter()
            .all(|r| r.filename.is_some() && r.code != 0xffff));
        assert_eq!(
            ORIGINAL_ANIMATION_CATALOG[23].filename,
            Some(b"breath01b.i3d".as_slice())
        );
        assert_eq!(ORIGINAL_ANIMATION_CATALOG[23].code, 0x202);
    }
    #[test]
    fn production_catalog_feeds_existing_sorted_index_without_reordering_resources() {
        use crate::animation_index::{AnimationIndexBackend, AnimationIndexState};
        struct Heap;
        impl AnimationIndexBackend for Heap {
            type Error = ();
            fn allocate(&mut self, bytes: u32) -> Result<u32, ()> {
                assert_eq!(bytes, 576 * 8);
                Ok(0x10000)
            }
            fn release(&mut self, _: u32) -> Result<(), ()> {
                Ok(())
            }
        }
        let mut state = AnimationIndexState::from_existing_globals(0, 0);
        let mut identity = 0x20000;
        init_original_animation_index(
            &mut state,
            |_| {
                identity += 4;
                Ok(identity)
            },
            &mut Heap,
        )
        .unwrap();
        assert_eq!(state.count(), 576);
        let index = state.table().unwrap();
        assert_eq!(index.get_anim_index(0x0001), 0);
        assert_eq!(index.get_anim_index(0x0202), 23);
        assert_eq!(index.get_anim_index(0x0154), 575);
    }

    #[test]
    fn original_animation_index_resolves_pumper_and_breath_codes_and_sentinel() {
        let anim_index = OriginalAnimationIndex::init_original();
        assert_eq!(anim_index.count(), 576);
        assert_eq!(
            anim_index.anim_name(0x0001),
            Some((0, b"breath01a.i3d".as_slice()))
        );
        assert_eq!(
            anim_index.anim_name(0x0153),
            Some((574, b"pumpar.i3d".as_slice()))
        );
        assert_eq!(
            anim_index.anim_name(0x0154),
            Some((575, b"pumpar hadice.i3d".as_slice()))
        );
        assert_eq!(anim_index.get_anim_index(0xdead_beef), -1);
        assert_eq!(anim_index.anim_name(0xdead_beef), None);
        assert_eq!(original_anim_info_name(-1), None);
        assert_eq!(original_anim_info_name(576), None);
    }

    #[test]
    fn owner_identity_boundary_is_explicit() {
        assert_eq!(
            bind_original_animation_catalog(|_| Ok::<_, ()>(0)),
            Err(AnimationCatalogError::NullFilenameIdentity { index: 0 })
        );
        assert_eq!(
            bind_original_animation_catalog(|_| Err::<u32, _>("owner unavailable")),
            Err(AnimationCatalogError::Identity("owner unavailable"))
        );
        // A public fixture supplies storage-domain identities, not production handles.
        let mut next = 0x1000;
        let records = bind_original_animation_catalog(|_| {
            next += 4;
            Ok::<_, ()>(next)
        })
        .unwrap();
        assert_eq!(records.len(), ORIGINAL_ANIMATION_CATALOG.len());
        assert_eq!(records.last().unwrap().resource_identity, 0);
        assert_eq!(records.last().unwrap().code, 0xffff);
    }

    #[test]
    fn preload_starts_enabled_and_noanimpreload_clears_it() {
        // Hand-derived: C_game::Init stores true, NOANIMPRELOAD clears.
        let mut state = AnimationPreloadState::default();
        assert!(state.enabled());
        state.disable();
        assert!(!state.enabled());
    }
}
