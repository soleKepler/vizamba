package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The phone's copies of the core's address classifier (`vizamba_core::reach`) and the little pure parts of internet radio. */
class ReachAndRadioTest {
    private fun place(typed: String) = classifyAddress(typed)!!.place

    @Test
    fun thisDeviceTheHomeNetworkAVpnAndTheInternetAreToldApart() {
        assertEquals(AddressPlace.ThisDevice, place("localhost:4533"))
        assertEquals(AddressPlace.ThisDevice, place("http://127.0.0.1:4533"))
        assertEquals(AddressPlace.ThisDevice, place("http://[::1]:4533"))
        assertEquals(AddressPlace.HomeNetwork, place("http://192.168.1.20:4533"))
        assertEquals(AddressPlace.HomeNetwork, place("10.0.0.5"))
        assertEquals(AddressPlace.HomeNetwork, place("172.16.4.2"))
        assertEquals(AddressPlace.Internet, place("172.32.4.2"))
        assertEquals(AddressPlace.HomeNetwork, place("169.254.1.1"))
        assertEquals(AddressPlace.HomeNetwork, place("http://nas"))
        assertEquals(AddressPlace.HomeNetwork, place("http://nas.local:4533"))
        assertEquals(AddressPlace.HomeNetwork, place("music.lan"))
        assertEquals(AddressPlace.HomeNetwork, place("http://[fd12:3456::1]:4533"))
        assertEquals(AddressPlace.Vpn, place("http://100.101.102.103:4533"))
        assertEquals(AddressPlace.Internet, place("http://100.63.0.1"))
        assertEquals(AddressPlace.Internet, place("http://100.128.0.1"))
        assertEquals(AddressPlace.Vpn, place("https://box.tail1234.ts.net"))
        assertEquals(AddressPlace.Vpn, place("http://[fd7a:115c:a1e0::1]"))
        assertEquals(AddressPlace.Internet, place("https://music.example.com"))
        assertEquals(AddressPlace.Internet, place("http://93.184.216.34"))
    }

    @Test
    fun aMissingSchemeMeansHttpsAndOtherSchemesAreNotAddresses() {
        assertEquals(AddressKind(AddressPlace.Internet, true), classifyAddress("music.example.com"))
        assertEquals(AddressKind(AddressPlace.HomeNetwork, false), classifyAddress("  http://nas:4533  "))
        assertEquals(AddressKind(AddressPlace.Internet, true), classifyAddress("https://user:pw@music.example.com/navidrome"))
        assertNull(classifyAddress("ftp://nas"))
        assertNull(classifyAddress(""))
        assertNull(classifyAddress("   "))
        assertNull(classifyAddress("http://"))
    }

    @Test
    fun theAdviceFollowsWhereTheAddressIsAndWhetherItIsEncrypted() {
        assertEquals(Advice.AwayFromHomeAndPlain, adviceFor("http://192.168.1.20:4533"))
        assertEquals(Advice.AwayFromHome, adviceFor("https://nas.local"))
        assertEquals(Advice.AwayFromHome, adviceFor("localhost:4533"))
        assertEquals(Advice.Unencrypted, adviceFor("http://93.184.216.34:4533"))
        assertEquals(Advice.None, adviceFor("https://music.example.com"))
        assertEquals(Advice.None, adviceFor("http://100.101.102.103:4533"))
        assertEquals(Advice.None, adviceFor(""))
        assertEquals(Advice.None, adviceFor("not an address"))
    }

    @Test
    fun aStationIsNotASong() {
        assertEquals("radio:42", radioMediaId("42"))
        assertTrue(isRadio("radio:42"))
        assertFalse(isRadio("srv:42"))
        assertFalse(isRadio(null))
        assertNull("nothing of a station is counted", libraryId("radio:42"))
        assertNull("nothing of a station reaches the server", serverId("radio:42"))
        assertFalse(isLocal("radio:42"))
    }

    @Test
    fun aStationsHostIsShownWithoutTheRestOfItsAddress() {
        assertEquals("stream.example:8000", stationHost("http://stream.example:8000/live.mp3?x=1"))
        assertEquals("radio.example", stationHost("https://user:secret@radio.example/a"))
        assertEquals("radio.example", stationHost("radio.example/live"))
        assertEquals("", stationHost(""))
    }

    @Test
    fun theTitleLineOfAStationIsSplitIntoArtistAndTitle() {
        assertEquals("Miles Davis" to "So What", radioNow("Miles Davis\nSo What"))
        assertEquals(null to "News at six", radioNow("News at six"))
        assertNull(radioNow(""))
        assertNull(radioNow("  "))
    }
}
