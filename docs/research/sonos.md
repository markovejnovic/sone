# Sonos control protocol: reference for dial

The protocol behavior was measured on Sonos hardware. The [example household](probes/sonos/captures/)
uses fictional room names, identifiers, addresses and settings. The fixtures preserve the
message formats and group relationships used by the tests. Opaque media server data is omitted.

## 0. Decisions

| Question | Answer |
|---|---|
| Transport | UPnP SOAP over plain HTTP/1.1 on `:1400`. No auth. Every response is `Connection: close`, so there is nothing to pool. |
| Discovery | mDNS `_sonos._tcp` via `mdns-sd` 0.23.1. Only one player is needed: `GetZoneGroupState` lists every player's IP. Stop browsing after that. SSDP gets no replies on this network. |
| HTTP client | Hand-rolled over `std::net::TcpStream` (about 40 lines). `ureq` 3.6 brings 10 crates (26 with default features) and has nothing to add: no keep-alive, TLS or redirects. |
| XML | `roxmltree` 0.21.3. GPUI 0.3 already pulls it in through `usvg` 0.49, so it costs nothing. DIDL in events is escaped twice, so it takes three nested parses. |
| State updates | Hybrid. GENA events are the main path. A full SOAP snapshot runs at startup. Fall back to polling when no initial NOTIFY arrives within about 3 s. The macOS application firewall held the NOTIFYs addressed to an ad-hoc-signed Rust binary (section 8.6). |
| Slider writes | One request in flight per (player, control) and the latest value wins. Floor of 50 ms between sends. Use `SetRelativeVolume` for steps. Updates are optimistic, and a 500 ms quiet window absorbs the echo event. |
| Household correction | **The Sub is bonded to the Gallery stereo pair, not the Studio Loft.** The Studio Loft has no sub. So the sub on/off and level controls belong to the Gallery (section 2). |

## 1. Wire basics

### 1.1 Request

```
POST /MediaRenderer/RenderingControl/Control HTTP/1.1
HOST: 192.0.2.11:1400
CONTENT-TYPE: text/xml; charset="utf-8"
SOAPACTION: "urn:schemas-upnp-org:service:RenderingControl:1#GetVolume"
CONTENT-LENGTH: 328

<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:GetVolume xmlns:u="urn:schemas-upnp-org:service:RenderingControl:1"><InstanceID>0</InstanceID><Channel>Master</Channel></u:GetVolume></s:Body></s:Envelope>
```

Every action in this document uses this envelope. Only the control URL, the service URN, the
action name and the argument elements change. Write the arguments in SCPD order. SoCo does the same; other orders were not
tried. `SOAPACTION` keeps its double quotes. Values are XML-escaped text, and booleans
are `0`/`1`.

| Service | Control URL | Event URL | URN |
|---|---|---|---|
| AVTransport | `/MediaRenderer/AVTransport/Control` | `/MediaRenderer/AVTransport/Event` | `urn:schemas-upnp-org:service:AVTransport:1` |
| RenderingControl | `/MediaRenderer/RenderingControl/Control` | `/MediaRenderer/RenderingControl/Event` | `urn:schemas-upnp-org:service:RenderingControl:1` |
| GroupRenderingControl | `/MediaRenderer/GroupRenderingControl/Control` | `/MediaRenderer/GroupRenderingControl/Event` | `urn:schemas-upnp-org:service:GroupRenderingControl:1` |
| ZoneGroupTopology | `/ZoneGroupTopology/Control` | `/ZoneGroupTopology/Event` | `urn:schemas-upnp-org:service:ZoneGroupTopology:1` |

The SCPDs (`/xml/RenderingControl1.xml`, `/xml/AVTransport1.xml`,
`/xml/GroupRenderingControl1.xml`, `/xml/ZoneGroupTopology1.xml`) are **byte-identical**
on all five models and both firmware lines.

### 1.2 Response

```
HTTP/1.1 200 OK
CONTENT-LENGTH: 288
CONTENT-TYPE: text/xml; charset="utf-8"
EXT:
Server: Linux UPnP/1.0 Sonos/98.1-00002 (ZPS22)
Connection: close

<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:GetVolumeResponse xmlns:u="urn:schemas-upnp-org:service:RenderingControl:1"><CurrentVolume>18</CurrentVolume></u:GetVolumeResponse></s:Body></s:Envelope>
```

The player closes the connection even when the request sends `Connection: keep-alive` (tested
with two requests from curl on one connection). Read to EOF, or read `CONTENT-LENGTH` bytes.
The response arguments are the element children of `<u:{Action}Response>`.

### 1.3 Faults

A fault is HTTP 500 with:

```xml
<s:Fault><faultcode>s:Client</faultcode><faultstring>UPnPError</faultstring><detail><UPnPError xmlns="urn:schemas-upnp-org:control-1-0"><errorCode>402</errorCode></UPnPError></detail></s:Fault>
```

These are the codes actually seen:

| Code | Meaning | Where it showed up |
|---|---|---|
| 401 | Invalid Action | `GetHeadphoneConnected` on every model, even though the SCPD lists it |
| 402 | Invalid Args | `GetEQ` with an EQ type the model lacks, for example `NightMode` on Five, One SL or Sub |
| 701 | Transition not available / not coordinator | `GetGroupVolume`/`GetGroupMute` on a non-coordinator (`.16`, `.14`) |
| 712 | Play mode not supported | `SetCrossfadeMode` while the source is Spotify Connect (Library) |
| 800 | (Sonos) not valid on this player | `GetRemainingSleepTimerDuration` on a non-coordinator; `GetVolumeDB`/`GetVolumeDBRange` everywhere |
| 803 | (Sonos) not valid on a satellite | Every RenderingControl read tried on the Play:1 surrounds except `GetVolume`, `GetMute`, `GetRoomCalibrationStatus` (and the 401 above) |
| HTTP 500, empty body | service absent | AVTransport and GroupRenderingControl on the Play:1 satellites |
| HTTP 503 | -- | GENA `SUBSCRIBE` on a satellite |
| HTTP 412 | Precondition Failed | GENA renew or unsubscribe with an unknown or superseded SID |

## 2. Example household

| Room (visible) | Player | IP | Model (`modelNumber`/`displayName`) | Firmware | RAM | Role |
|---|---|---|---|---|---|---|
| Gallery | RINCON_02AABBCC111501400 | .15 | S24 / Five | 98.1-00002 | 512 MB | visible, group coordinator, `LF,LF` |
| | RINCON_02AABBCC121601400 | .16 | S24 / Five | 98.1-00002 | 512 MB | hidden, `RF,RF` (holds the line-in jack in use) |
| | RINCON_02AABBCC131401400 | .14 | Sub / Sub | 86.12-00001 | 128 MB | hidden, `SW`, ZoneName `Sub` |
| Library | RINCON_02AABBCC211301400 | .13 | S22 / One SL | 98.1-00002 | 512 MB | visible, coordinator |
| Studio Loft | RINCON_02AABBCC311101400 | .11 | S9 / Playbar | 86.12-00001 | 128 MB | visible, coordinator, HT primary `LF,RF` |
| | RINCON_02AABBCC331701400 | .17 | S1 / Play:1 | 86.12-00001 | 128 MB | HT satellite `LR` |
| | RINCON_02AABBCC321201400 | .12 | S1 / Play:1 | 86.12-00001 | 128 MB | HT satellite `RR` |

Example playback state: Studio Loft PLAYING TV over optical
(`x-sonos-htastream:…:spdif`), volume 32. Gallery PAUSED on line-in, volume 24. Library
PAUSED on Spotify Connect, volume 18. No room is grouped with another.

**Correction to the brief.** The Gallery's `ChannelMapSet` is
`RINCON_02AABBCC111501400:LF,LF;RINCON_02AABBCC121601400:RF,RF;RINCON_02AABBCC131401400:SW`,
and the Studio Loft's `HTSatChanMapSet` has no `:SW` entry. `soco-cli` agrees:
`sonos 192.0.2.15 sub_gain` → `0`, `sonos 192.0.2.11 sub_gain` → `Error: Speaker
'Studio Loft' doesn't include a Sub`. The Studio Loft picture is Playbar + 2 × Play:1. The
Gallery picture is 2 × Five + Sub.

## 3. Discovery

`dns-sd -B _sonos._tcp` and the probe both see 7 instances named `RINCON_<uuid>@<room>`. The
TXT record of one resolved instance:

```
RINCON_02AABBCC211301400@Library._sonos._tcp.local. can be reached at Sonos-02AABBCC2113.local.:1443
 infohash=example locationid=lc_example vers=5 info=/api/v1/players/RINCON_02AABBCC211301400/info
 minApiVersion=1.1.0 protovers=1.55.0 mhhid=Sonos_00000000000000000000000001.00000000000000000001
 bootseq=14 mdnssequence=2 hhid=Sonos_00000000000000000000000001 wss=/websocket/api
 location=http://192.0.2.13:1400/xml/device_description.xml sslport=1443 uuid=RINCON_02AABBCC211301400
 hhsslport=1843 variant=1
```

- The SRV port is **1443**, the TLS local API (`wss=/websocket/api`). dial does not need it. Take the UPnP endpoint from the TXT key `location` and the UUID from `uuid`.
- The probe resolved all 7 players 97 to 302 ms after `browse()` (the `read` run in 9.1).
- mDNS only has to find **one** live player. Its `GetZoneGroupState` gives every player's `Location`. Then call `stop_browse` and `shutdown()`, and browse again only when every known IP stops answering (DHCP change, network switch).
- The model is not in the TXT record or in ZoneGroupState. Fetch `/xml/device_description.xml` once per UUID (9.9 KB, about 40 ms) and cache it by UUID plus `SoftwareVersion`. Read `modelNumber` (`S24`, `S22`, `S9`, `S1`, `Sub`), `modelName` (`Sonos Five`) and `displayName` (`Five`). The `Icon` attribute in ZoneGroupState is empty on S2, so the app needs its own room and model pictures.

## 4. Topology

### 4.1 Real `GetZoneGroupState`

Request: `ZoneGroupTopology#GetZoneGroupState` with no arguments, sent to any player. The
response is one `<ZoneGroupState>` argument whose text is escaped XML: 8,736 B of envelope,
5,981 B unescaped. Unescaped, with noise attributes trimmed (`…N more` stands for
`BootSeq`, `WirelessMode`, `ChannelFreq`, `MoreInfo` and similar):

```xml
<ZoneGroupState>
  <ZoneGroups>
    <ZoneGroup Coordinator="RINCON_02AABBCC211301400" ID="RINCON_02AABBCC211301400:100000003">
      <ZoneGroupMember UUID="RINCON_02AABBCC211301400" Location="http://192.0.2.13:1400/xml/device_description.xml" ZoneName="Library" Icon="" SoftwareVersion="98.1-00002" SWGen="2" IdleState="1" …24 more/>
    </ZoneGroup>
    <ZoneGroup Coordinator="RINCON_02AABBCC111501400" ID="RINCON_02AABBCC111501400:100000002">
      <ZoneGroupMember UUID="RINCON_02AABBCC111501400" Location="http://192.0.2.15:1400/xml/device_description.xml" ZoneName="Gallery" Icon="" SoftwareVersion="98.1-00002" SWGen="2" ChannelMapSet="RINCON_02AABBCC111501400:LF,LF;RINCON_02AABBCC121601400:RF,RF;RINCON_02AABBCC131401400:SW" IdleState="1" …24 more/>
      <ZoneGroupMember UUID="RINCON_02AABBCC131401400" Location="http://192.0.2.14:1400/xml/device_description.xml" ZoneName="Sub" Icon="" Invisible="1" SoftwareVersion="86.12-00001" SWGen="2" ChannelMapSet="RINCON_02AABBCC111501400:LF,LF;RINCON_02AABBCC121601400:RF,RF;RINCON_02AABBCC131401400:SW" IdleState="1" …24 more/>
      <ZoneGroupMember UUID="RINCON_02AABBCC121601400" Location="http://192.0.2.16:1400/xml/device_description.xml" ZoneName="Gallery" Icon="" Invisible="1" SoftwareVersion="98.1-00002" SWGen="2" ChannelMapSet="RINCON_02AABBCC111501400:LF,LF;RINCON_02AABBCC121601400:RF,RF;RINCON_02AABBCC131401400:SW" IdleState="1" …24 more/>
    </ZoneGroup>
    <ZoneGroup Coordinator="RINCON_02AABBCC311101400" ID="RINCON_02AABBCC311101400:100000001">
      <ZoneGroupMember UUID="RINCON_02AABBCC311101400" Location="http://192.0.2.11:1400/xml/device_description.xml" ZoneName="Studio Loft" Icon="" SoftwareVersion="86.12-00001" SWGen="2" HTSatChanMapSet="RINCON_02AABBCC311101400:LF,RF;RINCON_02AABBCC331701400:LR;RINCON_02AABBCC321201400:RR" IdleState="0" …24 more>
        <Satellite UUID="RINCON_02AABBCC331701400" Location="http://192.0.2.17:1400/xml/device_description.xml" ZoneName="Studio Loft" Icon="" Invisible="1" SoftwareVersion="86.12-00001" SWGen="2" HTSatChanMapSet="RINCON_02AABBCC311101400:LF,RF;RINCON_02AABBCC331701400:LR" IdleState="0" …24 more/>
        <Satellite UUID="RINCON_02AABBCC321201400" Location="http://192.0.2.12:1400/xml/device_description.xml" ZoneName="Studio Loft" Icon="" Invisible="1" SoftwareVersion="86.12-00001" SWGen="2" HTSatChanMapSet="RINCON_02AABBCC311101400:LF,RF;RINCON_02AABBCC321201400:RR" IdleState="0" …24 more/>
      </ZoneGroupMember>
    </ZoneGroup>
  </ZoneGroups>
  <VanishedDevices/>
</ZoneGroupState>
```

All 7 players, the satellites included, returned the same topology (normalized and
hashed). The 86.x players omit the `LineInActiveMask` attribute, which is why their payload is
147 B smaller. Latency was 21 to 68 ms.

### 4.2 Derivation rules

1. **Player**: every `ZoneGroupMember` and every `Satellite`, which sits nested *inside* its HT primary's `ZoneGroupMember`. The IP comes from the host part of `Location`.
2. **Room (visible zone)**: a `ZoneGroupMember` without `Invisible="1"`. The example has three: Library, Gallery, Studio Loft. Satellites always carry `Invisible="1"`. So do the right half of a stereo pair, a bonded Sub and bridges (`IsZoneBridge="1"`).
3. **Group**: a `ZoneGroup`. Its `Coordinator` attribute is the UUID that owns the transport, sleep timer, play mode and group volume. The rooms in a group are its visible members.
4. **Stereo pair**: a `ChannelMapSet` with `<uuid>:LF,LF` and `<uuid>:RF,RF`. The visible member is the `LF,LF` one.
5. **Sub**: `:SW` in the room's `ChannelMapSet` (bonded to a pair or a single speaker, as in the Gallery) or in `HTSatChanMapSet` (bonded to a soundbar). The Sub appears as its own invisible `ZoneGroupMember` with `ZoneName="Sub"`, not as a `Satellite`.
6. **Home theatre**: the visible member has `HTSatChanMapSet`. The entries are `<primary>:LF,RF`, `<sat>:LR`, `<sat>:RR` and an optional `<sub>:SW`. Each satellite carries a reduced map that names only itself.
7. **Channel of a player**: find the entry in either map that starts with its own UUID and take the part after the `:`. SoCo collapses `LF,LF` to `LF`.
8. **Model per player**: not in the topology; see section 3.

### 4.3 How SoCo and soco-cli decide

- `soco/zonegroupstate.py` `parse_zone_group_member`: every `ZoneGroupMember` and `Satellite` element goes into `all_zones`. The ones whose `Invisible` is not `"1"` also go into `visible_zones`. `_is_coordinator` is `uuid == ZoneGroup@Coordinator`. `_is_satellite` is true for `Satellite` elements. `_channel` comes from `ChannelMapSet`/`HTSatChanMapSet` as in rule 7. `has_subwoofer` is `":SW" in channel_map`. The payload is XSLT-sorted before comparison so it can be deduplicated. Polls are cached for 5 s (`POLLING_CACHE_TIMEOUT`) and skipped entirely while a ZoneGroupTopology subscription is live. A poll aimed at a satellite goes to its parent instead, because SoCo says satellites can return stale payloads. They did not here.
- `soco-cli`: `sonos <ip> visible_zones` printed `"Gallery", "Library", "Studio Loft"` and `all_zones` printed all 7. `pause_all` calls `pause()` on every visible zone and ignores errors, because SoCo's `pause` is `@only_on_master`. `ungroup_all_in_group` calls `unjoin()` on each visible non-coordinator member. `party_mode` sends `join(self)` to every other visible zone.
- SoCo's `is_soundbar` matches model-name suffixes (`arc`, `beam`, `playbar`, `playbase`, `ray`, `sonos amp`, …). dial should detect capabilities from the player's answers instead (section 7).

## 5. Who receives each command

| Control | Target player |
|---|---|
| Transport, now playing, play mode, crossfade, sleep timer | **Group coordinator** (AVTransport). A member's AVTransport reports `STOPPED` with `CurrentURI=x-rincon:<coordinator>`, which is misleading. |
| Group volume and group mute | **Group coordinator** (GroupRenderingControl). Anything else returns 701. |
| Room volume, mute, bass, treble, loudness, balance | The room's **visible player** (RenderingControl). Bonded players mirror it: `.15`, `.16` and `.14` all read volume 24, and the Play:1s read 32 like the Playbar. |
| HT EQ (night, speech, surround) | The **HT primary**, Studio Loft `.11`. Satellites return 803. |
| Sub on/off and level | The room's visible player (`.15` for the Gallery). |
| Join a group | The **joining room's** visible player. |
| Leave a group | The **leaving room's** visible player. |
| Topology | Any player. |

## 6. Control reference

`I0` below is `<InstanceID>0</InstanceID>`. "Exercised" means the exact envelope was sent to
the Library with a value equal to its current state (section 11). Write envelopes not marked
exercised follow the SCPD signatures and SoCo, and were **not** sent.

### 6.1 Transport (AVTransport, coordinator)

| Action | Arguments | Notes |
|---|---|---|
| `GetTransportInfo` | `I0` | → `CurrentTransportState` ∈ `STOPPED`, `PLAYING`, `PAUSED_PLAYBACK`, `TRANSITIONING` |
| `GetCurrentTransportActions` | `I0` | → `Actions`, comma-separated. Use it to enable buttons. |
| `Play` | `I0<Speed>1</Speed>` | |
| `Pause` | `I0` | |
| `Stop` | `I0` | Sources whose actions list `Stop` but not `Pause` |
| `Next` / `Previous` | `I0` | Show only when `Actions` contains `Next` / `Previous` |

Real responses from the Studio Loft while TV was playing:

```xml
<u:GetTransportInfoResponse xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><CurrentTransportState>PLAYING</CurrentTransportState><CurrentTransportStatus>OK</CurrentTransportStatus><CurrentSpeed>1</CurrentSpeed></u:GetTransportInfoResponse>
<u:GetCurrentTransportActionsResponse xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><Actions>Set, Play</Actions></u:GetCurrentTransportActionsResponse>
```

The Gallery (paused line-in) and the Library (paused Spotify Connect) both reported
`Set, Stop, Play`. The TV source offers no Pause, Next or Previous. For a queue or streaming
source the list is expected to grow to something like
`Set, Stop, Pause, Play, X_DLNA_SeekTime, Next, Previous, X_DLNA_SeekTrackNr`
(**unverified**: no room was playing a queue). The UI should not hard-code that list. It
should gate on the tokens. **Pause all** sends `Pause` to every coordinator whose state is
`PLAYING` and whose actions contain `Pause`. If a playing source lists `Stop` but not
`Pause`, send `Stop`. The playing TV source listed neither. Skip it or offer mute, and say so in the UI.

#### Now playing (read-only status)

Read `GetMediaInfo` (`CurrentURI`, `CurrentURIMetaData`) and `GetPositionInfo`
(`TrackURI`, `TrackMetaData`) on the coordinator. The metadata is DIDL-Lite, escaped
**once** inside the SOAP text. Real Studio Loft `GetMediaInfo`:

```xml
<u:GetMediaInfoResponse xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><NrTracks>1</NrTracks><MediaDuration>NOT_IMPLEMENTED</MediaDuration><CurrentURI>x-sonos-htastream:RINCON_02AABBCC311101400:spdif</CurrentURI><CurrentURIMetaData>&lt;DIDL-Lite xmlns:dc=&quot;http://purl.org/dc/elements/1.1/&quot; xmlns:upnp=&quot;urn:schemas-upnp-org:metadata-1-0/upnp/&quot; xmlns:r=&quot;urn:schemas-rinconnetworks-com:metadata-1-0/&quot; xmlns=&quot;urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/&quot;&gt;&lt;item id=&quot;spdif-input&quot; parentID=&quot;0&quot; restricted=&quot;false&quot;&gt;&lt;dc:title&gt;RINCON_02AABBCC311101400&lt;/dc:title&gt;&lt;upnp:class&gt;object.item.audioItem.linein.homeTheater&lt;/upnp:class&gt;&lt;res protocolInfo=&quot;spdif&quot;&gt;x-sonos-htastream:RINCON_02AABBCC311101400:spdif&lt;/res&gt;&lt;/item&gt;&lt;/DIDL-Lite&gt;</CurrentURIMetaData><NextURI></NextURI><NextURIMetaData></NextURIMetaData><PlayMedium>NETWORK</PlayMedium><RecordMedium>NOT_IMPLEMENTED</RecordMedium><WriteStatus>NOT_IMPLEMENTED</WriteStatus></u:GetMediaInfoResponse>
```

Library `GetPositionInfo` (paused Spotify Connect). Note `NOT_IMPLEMENTED` where the metadata
should be:

```xml
<u:GetPositionInfoResponse xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><Track>1</Track><TrackDuration>NOT_IMPLEMENTED</TrackDuration><TrackMetaData>NOT_IMPLEMENTED</TrackMetaData><TrackURI>x-sonos-vli:RINCON_02AABBCC211301400:2,spotify:00000000000000000000000000000001</TrackURI><RelTime>NOT_IMPLEMENTED</RelTime><AbsTime>NOT_IMPLEMENTED</AbsTime><RelCount>2147483647</RelCount><AbsCount>2147483647</AbsCount></u:GetPositionInfoResponse>
```

The DIDL title is useless for inputs: the TV title is the player's RINCON id, and the line-in
track title is "Audio Component". Pick the label from the URI scheme first and use the DIDL
only for tracks:

| `AVTransportURI` prefix | Label | Observed |
|---|---|---|
| `x-sonos-htastream:` | "TV" | yes (Studio Loft) |
| `x-rincon-stream:` | "Line-In" (`AVTransportURIMetaData` `dc:title` is `Line-In`) | yes (Gallery) |
| `x-sonos-vli:…,spotify:` | "Spotify"; the track title should arrive in `CurrentTrackMetaData` while playing | prefix yes, track title **unverified** |
| `x-sonos-vli:…,airplay:` | "AirPlay" | no |
| `x-rincon:<uuid>` | member of a group: read the coordinator | yes (`.16`, `.14`) |
| `x-rincon-queue:`, `x-sonos-spotify:`, `x-file-cifs:`, `http(s):` | `dc:title` and `dc:creator` from track DIDL | **unverified** |
| `x-sonosapi-stream:`, `x-sonosapi-radio:`, `x-rincon-mp3radio:`, `aac:`, `hls-radio:` | station from `AVTransportURIMetaData` `dc:title`, song from `r:streamContent` | **unverified** |
| empty | nothing | -- |

The prefix table comes from SoCo's `SOURCES`. The DIDL element names are local names in
namespaces `dc` (`http://purl.org/dc/elements/1.1/`), `upnp` and `r`
(`urn:schemas-rinconnetworks-com:metadata-1-0/`).

### 6.2 Volume and mute

Room (RenderingControl, the room's visible player):

| Action | Arguments | Range | Notes |
|---|---|---|---|
| `GetVolume` | `I0<Channel>Master</Channel>` | 0..100 (ui2, step 1) | |
| `SetVolume` | `I0<Channel>Master</Channel><DesiredVolume>N</DesiredVolume>` | 0..100 | **exercised** (18 → 18) |
| `SetRelativeVolume` | `I0<Channel>Master</Channel><Adjustment>±N</Adjustment>` | i4; device clamps | → `NewVolume`. **exercised** (`Adjustment` 0 → `NewVolume` 18) |
| `GetMute` / `SetMute` | `I0<Channel>Master</Channel>` / `+<DesiredMute>0\|1</DesiredMute>` | bool | |

```xml
<u:SetRelativeVolumeResponse xmlns:u="urn:schemas-upnp-org:service:RenderingControl:1"><NewVolume>18</NewVolume></u:SetRelativeVolumeResponse>
```

Group (GroupRenderingControl, **coordinator only**):

| Action | Arguments | Notes |
|---|---|---|
| `GetGroupVolume` | `I0` | → `CurrentVolume`. Equals the member volume for a single-room group (32/32, 24/24, 18/18). |
| `SetGroupVolume` | `I0<DesiredVolume>N</DesiredVolume>` | Scales the members by the ratios in the last snapshot (per SoCo; **unverified**) |
| `SetRelativeGroupVolume` | `I0<Adjustment>±N</Adjustment>` | → `NewVolume`. **exercised** (`Adjustment` 0 → `NewVolume` 18) |
| `SnapshotGroupVolume` | `I0` | Records the members' volume ratios. **exercised** (returns empty). SoCo calls it before every group volume get, set or relative set. dial should call it once at the start of a group-volume drag. |
| `GetGroupMute` / `SetGroupMute` | `I0` / `I0<DesiredMute>0\|1</DesiredMute>` | |

The members' individual sliders use the RenderingControl actions on each visible member.
How the group volume relates to member volumes in a multi-room group (SoCo describes it as
proportional to the snapshot) is **unverified**, because no rooms were grouped and grouping
was off-limits.

### 6.3 Play mode and crossfade (AVTransport, coordinator)

| Action | Arguments |
|---|---|
| `GetTransportSettings` | `I0` → `PlayMode` |
| `SetPlayMode` | `I0<NewPlayMode>MODE</NewPlayMode>`. **exercised** (`NORMAL` → `NORMAL`, HTTP 200 even on Spotify Connect) |
| `GetCrossfadeMode` | `I0` → `CrossfadeMode` 0/1 |
| `SetCrossfadeMode` | `I0<CrossfadeMode>0\|1</CrossfadeMode>`. **exercised** (sent 0 while 0: **712** on Spotify Connect) |

Shuffle and repeat share one enum (`soco.core.PLAY_MODES`):

| `PlayMode` | shuffle | repeat |
|---|---|---|
| `NORMAL` | off | off |
| `REPEAT_ALL` | off | all |
| `REPEAT_ONE` | off | one |
| `SHUFFLE_NOREPEAT` | on | off |
| `SHUFFLE` | on | all |
| `SHUFFLE_REPEAT_ONE` | on | one |

The AVTransport event carries `r:CurrentValidPlayModes`. It was **empty** for TV, line-in and
Spotify Connect, and the device rejected crossfade (712) in that state. Disable shuffle,
repeat and crossfade whenever it is empty. For a queue the value is expected to be something
like `SHUFFLE,REPEAT,REPEATONE,CROSSFADE` (**unverified**). Map each token to a control.

### 6.4 Sound (RenderingControl, visible player)

| Control | Read | Write | Range |
|---|---|---|---|
| Bass | `GetBass` `I0` → `CurrentBass` | `SetBass` `I0<DesiredBass>N</DesiredBass>` | -10..10 (SCPD) |
| Treble | `GetTreble` `I0` → `CurrentTreble` | `SetTreble` `I0<DesiredTreble>N</DesiredTreble>` | -10..10 (SCPD) |
| Loudness | `GetLoudness` `I0<Channel>Master</Channel>` | `SetLoudness` `…<DesiredLoudness>0\|1</DesiredLoudness>` | bool |
| Balance | `GetVolume` with `<Channel>LF</Channel>` and `<Channel>RF</Channel>` | `SetVolume` per channel | 0..100 each; centre is `100/100` |

Balance read `LF=100, RF=100` on Gallery, Library, Studio Loft and the Sub. SoCo models
balance as the (LF, RF) pair: full left is `(100, 0)`. Offer it only for a stereo pair
(Gallery), as the brief says. Whether the pair master forwards the per-channel volume to the
`RF` Five is **unverified**.

Current values: Gallery bass 0, treble 0, loudness 0. Library 0, 0, loudness 1. Studio Loft
0, 0, loudness 1.

### 6.5 Home theatre and sub (RenderingControl `GetEQ`/`SetEQ`)

```
GetEQ: I0<EQType>NightMode</EQType>                          → <CurrentValue>0</CurrentValue>
SetEQ: I0<EQType>NightMode</EQType><DesiredValue>1</DesiredValue>
```

`SetEQ` was **exercised** only as `SubGain` 0 → 0 on the Library: HTTP 200, and a RenderingControl
NOTIFY 33 ms later. `EQValue` is `i2`, and the SCPD gives no ranges for EQ types; the ranges
below are SoCo's validation.

| Control | `EQType` (Get/SetEQ) | Event variable in `LastChange` | Values | Live value |
|---|---|---|---|---|
| Night mode | `NightMode` | `NightMode` | 0/1 | LR 0 |
| Speech enhancement | `DialogLevel` | `DialogLevel` | 0/1 on Playbar (`SupportsMaxDialogLevel`=0). 0..4 on Arc Ultra / Beam Ultra (SoCo). | LR 0 |
| (Ultra only) speech switch | `SpeechEnhanceEnabled` | `SpeechEnhanceEnabled` | 0/1. The Playbar also answers 0; SoCo uses it only on Ultra bars. | LR 0 |
| Surround on/off | `SurroundEnable` | **`SurroundEnabled`** | 0/1 | LR 1 |
| Surround level (TV) | `SurroundLevel` | `SurroundLevel` | -15..15 | LR 0 |
| Surround level (music) | `MusicSurroundLevel` | `MusicSurroundLevel` | -15..15 | LR 0 |
| Music surround mode | `SurroundMode` | `SurroundMode` | 0 = ambient, 1 = full | LR 0 |
| Sub on/off | `SubEnable` | **`SubEnabled`** | 0/1 | Gallery 1 |
| Sub level | `SubGain` | `SubGain` | -15..15 | Gallery 0 |

The EQ type names differ from the event names for two controls: `SubEnable` vs `SubEnabled`
and `SurroundEnable` vs `SurroundEnabled`. Map both spellings to one field.

For the brief's "surround level" control, use `SurroundLevel` while the source is TV and
`MusicSurroundLevel` otherwise, or show one slider that writes whichever applies. Which one
the Sonos app shows is a product choice, not something the protocol decides.

**Sub capability cannot be probed with `GetEQ`.** `GetEQ SubEnable` returned `1` and
`SubGain` `0` on the Library and on the Studio Loft, neither of which has a sub. Use the
topology (`:SW`, rule 4.2.5). `HeightChannelLevel` also answers 0 everywhere and means
nothing here.

### 6.6 Sleep timer (AVTransport, coordinator)

| Action | Arguments | Notes |
|---|---|---|
| `GetRemainingSleepTimerDuration` | `I0` | → `RemainingSleepTimerDuration` (`""` when off, else `H:MM:SS`) and `CurrentSleepTimerGeneration` (ui4). 800 on a non-coordinator. |
| `ConfigureSleepTimer` | `I0<NewSleepTimerDuration>0:30:00</NewSleepTimerDuration>` | `""` cancels. **exercised** with `""` (no timer → no timer; generation stayed 0). Maximum is `23:59:59` (SoCo maps a 402 to "0..86399 s"). |

```xml
<u:GetRemainingSleepTimerDurationResponse xmlns:u="urn:schemas-upnp-org:service:AVTransport:1"><RemainingSleepTimerDuration></RemainingSleepTimerDuration><CurrentSleepTimerGeneration>0</CurrentSleepTimerGeneration></u:GetRemainingSleepTimerDurationResponse>
```

The remaining time is **not evented**. Only `r:SleepTimerGeneration` is in the AVTransport
`LastChange`. Read the duration once when the generation changes (and at startup), then
count down locally and re-read every 60 s or so to correct drift. The remaining-time format
`H:MM:SS` comes from SoCo's parser. With no timer running, only the empty form was seen.

### 6.7 Grouping (AVTransport)

| Operation | Send to | Action and arguments |
|---|---|---|
| Add room R to the current room's group | R's visible player | `SetAVTransportURI` `I0<CurrentURI>x-rincon:RINCON_<coordinator uuid></CurrentURI><CurrentURIMetaData></CurrentURIMetaData>` |
| Remove room R | R's visible player | `BecomeCoordinatorOfStandaloneGroup` `I0` → `DelegatedGroupCoordinatorID`, `NewGroupID` |
| Group all (party) | every visible room not already in the target group | the join above, aimed at the target coordinator |
| Ungroup all | every visible non-coordinator member of every multi-room group | `BecomeCoordinatorOfStandaloneGroup` |

Every non-coordinator member already shows the join URI in its own AVTransport:
`.16`/`.14` read `CurrentURI=x-rincon:RINCON_02AABBCC111501400`. None of these writes was
sent. What happens when the coordinator itself leaves (SoCo: "seems to work ok"; the response
names a delegated coordinator) and when the leader of another multi-room group is told to
join is **unverified**. After any grouping write, wait for the ZoneGroupTopology event (or
re-read `GetZoneGroupState`) before redrawing. The topology is the truth. Never use hidden
players (`.16`, `.14`, the Play:1s) as join or leave targets.

## 7. Per-model capabilities (live)

| Probe | Playbar S9 (86.12) | Five S24 pair master (98.1) | One SL S22 (98.1) | Sub (86.12, bonded) | Play:1 satellite (86.12) |
|---|---|---|---|---|---|
| Services in description | + `HTControl`, no `AudioIn` | + `AudioIn` (line-in) | standard | standard | only `RenderingControl` under MediaRenderer |
| `GetEQ NightMode`/`DialogLevel`/`Surround*` | 0 / 0 / values | 402 | 402 | 402 | 803 |
| `GetEQ SubEnable`/`SubGain` | 1 / 0 (no sub!) | 1 / 0 (has sub) | 1 / 0 (no sub) | 1 / 0 | 803 |
| `AudioDelay*` | 0, 1, 1 | 402 | 402 | 402 | 803 |
| `SonarEnabled` (Trueplay) via GetEQ | 402 (event says 0) | 402 (event says 1) | 402 (event says 0) | 402 | 803 |
| `GetRoomCalibrationStatus` | 0/0 | 1/1 | 0/0 | 1/1 | 0/0 |
| `SpeakerSize` (event) | 6 | 7 | 5 | -- | -- |
| Bass/Treble/Loudness | yes | yes | yes | yes | 803 |
| AVTransport / GroupRenderingControl | yes | yes | yes | yes (member: 701 on group calls) | HTTP 500, empty body |
| GENA SUBSCRIBE | yes | yes (`.16` too) | yes | not tried | 503 |

**Capability detection for dial.** Treat a room as having HT controls when its initial
RenderingControl NOTIFY contains `NightMode`, or when `GetEQ NightMode` succeeds; it returns
402 otherwise. The Playbar's `LastChange` carries `DialogLevel`, `SpeechEnhanceEnabled`,
`Surround*`, `AudioDelay*` and `NightMode`. The Five, the One SL and the Five's RF half carry
no HT variables: only volume, mute, bass, treble, loudness, `OutputFixed`, `SpeakerSize`,
`Sub*`, `Sonar*` and `PresetNameList`. Treat a room as having a sub when its map contains `:SW`.

### 7.1 Firmware: 86.12 vs 98.1

All seven players are S2: `swGen=2` in the description, `SWGen="2"` in the topology, one
household id, `DisplaySoftwareVersion` 27.5 everywhere. The four oldest players (Playbar,
both Play:1s, Sub: 128 MB RAM, `minCompatibleVersion` 85.0) run 86.12-00001. The Fives and
the One SL (512 MB, `minCompatibleVersion` 97.0) run 98.1-00002. The topology event
advertises 98.1-00002 as the household's `AvailableSoftwareUpdate`, yet those four stay on
86.12. For dial it does not matter:

- The RenderingControl, AVTransport, GroupRenderingControl and ZoneGroupTopology SCPDs are byte-identical across both lines.
- The `LastChange` schema is the same. The only topology difference seen is the missing `LineInActiveMask` attribute.
- The 86.12 Playbar is slower: median 29-30 ms vs 20-24 ms, and p95 47 ms vs 28-30 ms (section 10). It is on 2.4 GHz (`ChannelFreq="2452"`), while the 98.1 players are on 5 GHz.

S1 (swGen 1, 11.x/57.x firmware) would be a separate household on a different app. None
exists here, so dial need not handle it.

## 8. Eventing (GENA), tested on macOS

### 8.1 Exchange

A 40-line Python listener on `192.0.2.20:3400` ran under uv's CPython 3.10. That binary
already had an "Allow incoming connections" firewall rule.

```
SUBSCRIBE /MediaRenderer/RenderingControl/Event HTTP/1.1
HOST: 192.0.2.11:1400
CALLBACK: <http://192.0.2.20:3400/11/MediaRenderer/RenderingControl/Event>
NT: upnp:event
TIMEOUT: Second-300

HTTP/1.1 200 OK
SID: uuid:RINCON_02AABBCC311101400_sub1000000006
TIMEOUT: Second-300
Server: Linux UPnP/1.0 Sonos/86.12-00001 (ZPS9)
Connection: close
```

The initial NOTIFY (no state change needed) arrived for all four services:

```
NOTIFY /11/MediaRenderer/RenderingControl/Event HTTP/1.1
HOST: 192.0.2.20:3400
CONNECTION: close
CONTENT-TYPE: text/xml
CONTENT-LENGTH: 1560
NT: upnp:event
NTS: upnp:propchange
SID: uuid:RINCON_02AABBCC311101400_sub1000000006
SEQ: 0
X-SONOS-SERVICETYPE: RenderingControl

<e:propertyset xmlns:e="urn:schemas-upnp-org:event-1-0"><e:property><LastChange>&lt;Event xmlns=&quot;urn:schemas-upnp-org:metadata-1-0/RCS/&quot;&gt;&lt;InstanceID val=&quot;0&quot;&gt;&lt;Volume channel=&quot;Master&quot; val=&quot;32&quot;/&gt;…&lt;/InstanceID&gt;&lt;/Event&gt;</LastChange></e:property></e:propertyset>
```

Reply `HTTP/1.1 200 OK` with `Content-Length: 0`. No chunked bodies were seen. Every NOTIFY
had `CONTENT-LENGTH`.

The four SUBSCRIBEs to `.11` went out back to back. Their initial NOTIFYs arrived
within 200 ms of one another:

| Service on `.11` | Initial NOTIFY arrival, relative to the first | Body |
|---|---|---|
| RenderingControl | 0 ms | 1,560 B |
| AVTransport | +36 ms | 3,910 B |
| GroupRenderingControl | +130 ms | 248 B |
| ZoneGroupTopology | +198 ms | 10,887 B |

A lone ZoneGroupTopology SUBSCRIBE on `.15` got its NOTIFY 47 ms after the request
went out. Under rapid resubscribes, the ZoneGroupTopology initial NOTIFY took up to 800 ms.

### 8.2 Payloads

**RenderingControl** (Playbar, decoded once):

```xml
<Event xmlns="urn:schemas-upnp-org:metadata-1-0/RCS/"><InstanceID val="0">
  <Volume channel="Master" val="32"/><Volume channel="LF" val="100"/><Volume channel="RF" val="100"/>
  <Mute channel="Master" val="0"/><Mute channel="LF" val="0"/><Mute channel="RF" val="0"/>
  <Bass val="0"/><Treble val="0"/><Loudness channel="Master" val="1"/><OutputFixed val="0"/>
  <SpeakerSize val="6"/><SubGain val="0"/><SubCrossover val="0"/><SubPolarity val="0"/><SubEnabled val="1"/>
  <DialogLevel val="0"/><SpeechEnhanceEnabled val="0"/><SurroundLevel val="0"/><MusicSurroundLevel val="0"/>
  <AudioDelay val="0"/><AudioDelayLeftRear val="1"/><AudioDelayRightRear val="1"/><NightMode val="0"/>
  <SurroundEnabled val="1"/><SurroundMode val="0"/><HeightChannelLevel val="0"/><SonarEnabled val="0"/>
  <SonarCalibrationAvailable val="0"/><PresetNameList val="FactoryDefaults"/>
</InstanceID></Event>
```

The Library and the Gallery carry the same list minus everything from `DialogLevel` to
`HeightChannelLevel`. One initial RenderingControl NOTIFY replaces 13+ reads.

**AVTransport** (Library, decoded once; DIDL values decoded a second time):

```
TransportState=PAUSED_PLAYBACK  CurrentPlayMode=NORMAL  CurrentCrossfadeMode=0  NumberOfTracks=1  CurrentTrack=1
CurrentTrackURI=x-sonos-vli:RINCON_02AABBCC211301400:2,spotify:00000000000000000000000000000001
CurrentTrackMetaData=<DIDL-Lite …><item id="-1" parentID="-1" restricted="true"><res protocolInfo=":*:*:*">x-sonos-vli:…</res><r:audioInputIcon></r:audioInputIcon><dc:title> </dc:title><upnp:class>object.item</upnp:class><r:episodeNumber>0</r:episodeNumber></item></DIDL-Lite>
r:NextTrackURI=  r:EnqueuedTransportURI=  AVTransportURI=x-sonos-vli:…
AVTransportURIMetaData=<DIDL-Lite …><item id="spotify" parentID="0" restricted="false"><dc:title>Spotify</dc:title><upnp:class>object.item.audioItem.linein</upnp:class>…<vli cookie="6" group=""></vli></item></DIDL-Lite>
CurrentTransportActions=Set, Stop, Play  r:CurrentValidPlayModes=  r:DirectControlClientID=spotify.connect.adapter
r:DirectControlIsSuspended=1  TransportStatus=OK  r:SleepTimerGeneration=0  r:AlarmRunning=0  r:SnoozeRunning=0  r:RestartPending=0
(+ 8 NOT_IMPLEMENTED/NONE recording fields)
```

36 variables in total. The raw form has the DIDL as an attribute value inside escaped XML,
so it is escaped twice (`&amp;lt;DIDL-Lite …`). TV (Studio Loft) and line-in (Gallery) look
the same, with `CurrentTransportActions=Set, Play` and `Set, Stop, Play` respectively.

**GroupRenderingControl** is not wrapped in `LastChange`:

```xml
<e:propertyset xmlns:e="urn:schemas-upnp-org:event-1-0"><e:property><GroupVolume>32</GroupVolume></e:property><e:property><GroupMute>0</GroupMute></e:property><e:property><GroupVolumeChangeable>1</GroupVolumeChangeable></e:property></e:propertyset>
```

**ZoneGroupTopology** has one `e:property` per variable. `ZoneGroupState` holds the same
escaped XML as section 4.1. The other properties are `ThirdPartyMediaServersX`,
`AvailableSoftwareUpdate`, `AlarmRunSequence`, `ZoneGroupName`, `ZoneGroupID`,
`ZonePlayerUUIDsInGroup`, `MuseHouseholdId`, `AreasUpdateID`, `SourceAreasUpdateID` and
`NetsettingsUpdateID`. Ignore everything but `ZoneGroupState`.

Incremental `LastChange` events carry only the variables that were written. Each of these
same-value writes to the Library produced an event:

| Write | Event | Delay after the SOAP response |
|---|---|---|
| `SetRelativeVolume(0)` | RC `SEQ 1`: `Volume` Master/LF/RF | 14 ms |
| `SetVolume(18)` | RC `SEQ 2`: same | 20 ms |
| `SetRelativeGroupVolume(0)` | RC `SEQ 3` + GRC `SEQ 1` | 19 ms, 47 ms |
| `SetEQ(SubGain, 0)` | RC `SEQ 4`: `SpeakerSize`, `Sub*` | 33 ms |
| `SetPlayMode(NORMAL)`, `ConfigureSleepTimer("")` | none | -- |

So an event echoes every volume or EQ write, even when nothing changed.

### 8.3 SID, TIMEOUT, renew, unsubscribe

- **Renew**: `SUBSCRIBE` with `SID: uuid:…` and `TIMEOUT`, no `CALLBACK` and no `NT`. → 200 with the same SID. No new initial NOTIFY.
- **Unknown SID** (renew or unsubscribe) → `412 Precondition Failed`.
- **TIMEOUT**: `Second-300`, `Second-3600` and `Second-7200` are honoured as asked. `Second-86400`, `infinite` and an omitted header all give `Second-86400`, the cap.
- **One subscription per (service, CALLBACK URL).** Subscribing again with an *identical* `CALLBACK` silently replaces the old SID: the old one then gets 412 on UNSUBSCRIBE, so it no longer exists. Different callback paths (`/a`, `/b`) coexist, and both renew. This explains a first run where only 2 of 4 rapid `ZoneGroupTopology` SUBSCRIBEs got an initial NOTIFY: the other two had already been superseded. Use a stable callback per (player, service), for example `http://<ip>:<port>/<uuid>/<service>`. A restarted app with the same URL then replaces its own stale subscriptions.
- **UNSUBSCRIBE**: `UNSUBSCRIBE <event-url>` with `SID:` → 200.
- `SEQ` starts at 0 and increments by 1 per NOTIFY on each SID.
- Satellites refuse to subscribe (503). Subscribe to the visible player.

### 8.4 Idle traffic

Two sets of subscriptions were held. Four on the Playbar ran for 564 s while it played TV.
Six ran for 1,011 s: 3 on the Library, 2 on the Gallery master and 1 on the hidden Five.
Apart from the initial NOTIFYs and the echo of the probe's own `SetEQ`, they produced
**zero** NOTIFYs. Playing an input (TV, line-in) sends nothing. Position is not an evented
variable at all.

### 8.5 Subscription plan for dial

- One RenderingControl subscription per visible room: volume, mute, bass, treble, loudness and all HT/sub EQ.
- AVTransport and GroupRenderingControl per group coordinator: transport, now-playing, play mode, crossfade, sleep generation, group volume.
- One ZoneGroupTopology subscription on any player: groups, rooms, members. If that player disappears, resubscribe elsewhere.
- For this example that is 3 + 3 + 3 + 1 = **10 subscriptions**. Request `Second-1800` and renew at about 1,500 s, so 10 tiny requests every 25 minutes. When a topology event shows a coordinator has changed, move the AVTransport and GroupRenderingControl subscriptions.
- Unsubscribe all on quit (and optionally when the window hides). A crash leaves stale subscriptions that the player abandons at TIMEOUT, or that the next run replaces if its callback URL is the same.
- Advertise the interface address that routes to the players. Determine it with a UDP `connect((player_ip, 1400))` + `local_addr()`. On a Mac with a VPN, the first interface may be the wrong one.

### 8.6 The macOS application firewall blocks it for an unsigned app

The ad hoc signed Rust probe received HTTP 200 for SUBSCRIBE but no NOTIFY within
10 seconds. The application firewall log showed a pending decision about whether
to allow inbound connections.

- The first inbound NOTIFY makes macOS show "Do you want the application … to accept incoming network connections?". The connection is held until someone answers. "Deny" makes events fail silently and permanently: SUBSCRIBE keeps returning 200 and nothing ever arrives.
- mDNS (UDP 5353) and all outbound SOAP from the same binary passed without any prompt.
- Automatic allowance covers only properly signed software. An ad-hoc linker signature does not qualify.
- Whether a rebuilt binary (new cdhash) prompts again is **unverified**, but likely for ad-hoc signatures. Signing dev builds with one stable self-signed identity (`codesign -s "dial dev" -f`), or a one-time `sudo socketfilterfw --add <app> --unblockapp <app>`, should make a single "Allow" stick. Both are **unverified**.

### 8.7 Recommendation: hybrid

1. Startup: mDNS until the first player resolves, then `GetZoneGroupState`. Snapshot every room with SOAP in parallel (49 reads: 215 ms with 16 in flight, 745 ms with one connection per player, 1.2 s sequentially). Draw.
2. Subscribe as in 8.5. When the initial NOTIFYs arrive, they also refresh the full state. Do not *depend* on them.
3. If no NOTIFY at all arrives within **3 s** of the subscriptions (firewall prompt pending or denied, VPN routing, guest Wi-Fi isolation), switch to polling and show nothing alarming. Poll every 2 s while the window is key, every 10 s while it is visible but inactive, and not at all while it is hidden or occluded. One poll round is GetTransportInfo + GetVolume + GetMute + GetGroupVolume per room, plus GetZoneGroupState: 13 requests here. Keep trying to subscribe every few minutes. If NOTIFYs start arriving, stop polling.
4. Events win on every axis that matters here. A write's echo event arrived 14-47 ms after the SOAP response. Changes from the phone or the TV remote should arrive the same way, but no such change happened during the run. Idle cost is a thread blocked in `accept()` and no packets between renewals. A 2 s poll costs about 6 requests a second, each a TCP handshake to a 128 MB player, and still shows outside changes up to 2 s late.

## 9. Rust without tokio

### 9.1 Probe

The probe lives in `…/dial-wf1/sonos/probe/` (`Cargo.toml` + `src/main.rs`, 546 lines). It
uses only `mdns-sd` 0.23.1 (`default-features = false`) and `roxmltree` 0.21.3, and refuses
to send any action that does not start with `Get`. Commands: `discover`, `read`,
`bench <ip> <n>`, `gena <ip> [rc|avt|grc|zgt]`, `parse-event <file>`.

`read` output, trimmed:

```
mDNS: 7 players
  +  201ms RINCON_02AABBCC111501400   192.0.2.15   Gallery
  +   99ms RINCON_02AABBCC121601400   192.0.2.16   Gallery
  +   97ms RINCON_02AABBCC211301400   192.0.2.13   Library
  +  301ms RINCON_02AABBCC331701400   192.0.2.17   Studio Loft
  +  200ms RINCON_02AABBCC311101400   192.0.2.11   Studio Loft
  +  199ms RINCON_02AABBCC131401400   192.0.2.14   Sub
  +  302ms RINCON_02AABBCC321201400   192.0.2.12   Studio Loft
topology: 5981 bytes in 27.99ms, 3 groups
  group RINCON_02AABBCC111501400:100000002 coordinator=Gallery visible rooms=["Gallery"]
    RINCON_02AABBCC111501400 192.0.2.15 Gallery invisible=false satellite=false channel=LF,LF sub_in_bond=true sw=98.1-00002
    RINCON_02AABBCC131401400 192.0.2.14 Sub     invisible=true  satellite=false channel=SW    sub_in_bond=true sw=86.12-00001
    RINCON_02AABBCC121601400 192.0.2.16 Gallery invisible=true  satellite=false channel=RF,RF sub_in_bond=true sw=98.1-00002
    => transport=PAUSED_PLAYBACK group_volume=24 uri=x-rincon-stream:RINCON_02AABBCC121601400:0 title=Some("Line-In")
  group RINCON_02AABBCC211301400:100000003 coordinator=Library visible rooms=["Library"]
    => transport=PAUSED_PLAYBACK group_volume=18 uri=x-sonos-vli:…,spotify:… title=Some("Spotify")
  group RINCON_02AABBCC311101400:100000001 coordinator=Studio Loft visible rooms=["Studio Loft"]
    RINCON_02AABBCC331701400 192.0.2.17 Studio Loft invisible=true satellite=true channel=LR …
    RINCON_02AABBCC321201400 192.0.2.12 Studio Loft invisible=true satellite=true channel=RR …
    => transport=PLAYING group_volume=32 uri=x-sonos-htastream:RINCON_02AABBCC311101400:spdif
```

`parse-event` decoded the captured AVTransport NOTIFYs through all three layers in 78-211 µs
each:

```
CurrentTrackMetaData: Didl { title: Some("Audio Component"), class: Some("object.item"), .. }
AVTransportURIMetaData: Didl { title: Some("Line-In"), class: Some("object.item.audioItem.linein"), .. }
36 variables decoded in 77.792µs
```

### 9.2 Footprint

| Measure | Value |
|---|---|
| Crates in the probe's tree | 14 dependencies: `mdns-sd`, `fastrand`, `flume` 0.12, `spin`, `lock_api`, `scopeguard`, `if-addrs`, `libc`, `mio` 1.2, `log`, `socket-pktinfo`, `socket2` 0.6, `roxmltree`, `memchr` |
| Already in GPUI 0.3's tree (traced with `cargo tree --locked -i` in sloparness) | `roxmltree` 0.21.3 (via `usvg` 0.49), `flume` 0.12 (via `gpui_scheduler`), `lock_api`, `scopeguard`, `memchr`, `libc`, `log`. Probably new for dial: `mdns-sd`, `if-addrs`, `socket-pktinfo`, `mio`, `socket2`, `spin`, `fastrand` (not traced to gpui). |
| Clean build, release | 4.2 s wall, 14.6 s CPU (`~/.cargo/bin/cargo`, bypassing the mbx cache shim) |
| Clean build, dev | 2.0 s |
| Incremental release rebuild | 0.75 s |
| Binary | 1.6 MB release |
| `discover` (3 s window) | max RSS 3.2 MB, 0.00 s user CPU |
| Alternatives | `ureq` 3.6 no-default: 10 crates (`http`, `ureq-proto`, `httparse`, `base64`, `bytes`, …); defaults: 26. `quick-xml` 0.43 no-default: 2 (itself and `memchr`). |

`mdns-sd` thread model: `ServiceDaemon::new()` spawns one thread, `mDNS_daemon`, which runs a
`mio` poll loop. Results come back on a `flume` channel (`recv_timeout` blocking; the `async`
feature adds `recv_async`). Browse queries back off as 1, 2, 4 … s up to 1 h. The daemon also
wakes every 5 s for an interface check by default; per its source, `set_ip_check_interval(0)`
turns that off. Port 5353 coexists with mDNSResponder (it found every player). Call `shutdown()` once
the first player resolves.

### 9.3 HTTP

Use a hand-rolled client. A call is: connect with a 1.5 s timeout, `set_nodelay`, one
`write_all` of headers plus body, `read_to_end` (the player closes), split at `\r\n\r\n`, and
parse the status code. The probe's `http_request` and `parse_http_response` are 40 lines, and the
same function serves SUBSCRIBE, renew and UNSUBSCRIBE with custom methods. ureq would add 10
crates, and it has no keep-alive to exploit here because the player closes every connection.

The GENA listener is a `TcpListener` plus a NOTIFY reader of 26 lines (`read_notify`). Read headers to
`\r\n\r\n`, read `CONTENT-LENGTH` bytes, reply `HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n`,
and route by `SID`. Run it on one dedicated thread with blocking `accept()`. It costs nothing
while idle.

How it fits GPUI: GPUI 0.3 pulls in no tokio. `async-io`/`smol` arrive only through
`gpui-component` (`gpui-base`). Two simple shapes:

- **Threads**: a network worker thread that owns the per-player write queues (std or flume channel in, results out), the GENA accept thread, and `cx.background_executor()` tasks that await `flume::Receiver::recv_async` and push into entities. Blocking I/O never runs on GPUI's executor threads.
- **async-io**: if dial depends on `gpui-component` anyway, `async_io::Async<TcpStream>`/`Async<TcpListener>` on `cx.background_executor()`, with no extra threads.

### 9.4 XML

Use `roxmltree` everywhere. Payloads are at most 11 KB, a DOM is simple, and the crate is
already in the tree. Its parser unescapes text and attribute values, so the nesting resolves
by parsing the result again:

1. SOAP envelope → text of `<ZoneGroupState>`, `<TrackMetaData>`, `<CurrentURIMetaData>` → `Document::parse` again.
2. NOTIFY body → text of `<LastChange>` → parse → `<InstanceID>` children: element name, plus attributes `channel` and `val`.
3. A `val` that starts with `<DIDL-Lite` → parse a third time and read the local names `title`, `creator`, `album`, `class`, `streamContent`.

Match on `tag_name().name()` (the local name) because DIDL mixes `dc:`, `upnp:` and `r:`
prefixes. Each `Document` borrows its input, so copy the fields out before the string drops.
`quick-xml` only pays off for streaming or huge inputs, and neither applies here.

## 10. Latency, coalescing and optimistic UI

`GetVolume`, 50 sequential calls per player, two runs, hand-rolled Rust client:

| Player | Firmware | min | median | p95 | max |
|---|---|---|---|---|---|
| Library `.13` | 98.1 | 15.7 / 19.4 ms | 20.2 / 23.8 ms | 27.8 / 30.3 ms | 57.2 / 34.6 ms |
| Gallery `.15` | 98.1 | 17.0 / 17.5 ms | 21.1 / 20.7 ms | 27.6 / 27.7 ms | 37.0 / 32.7 ms |
| Studio Loft `.11` | 86.12 | 15.1 / 15.5 ms | 29.9 / 29.1 ms | 46.8 / 47.6 ms | 49.9 / 79.6 ms |

Ping averages 8.8, 12.6 and 13.6 ms respectively. TCP connect is about 9 ms (curl). A call
is therefore about two round trips, half of it the handshake that `Connection: close`
forces. Writes take the same time: the exercised writes answered in 20-38 ms, and their echo
events followed 14-47 ms later.

### 10.1 Coalescing drags

- **One request in flight per (player, control), and the latest value wins.** Keep a slot holding `pending: Option<T>` and `in_flight: bool`. A drag overwrites `pending`. When the in-flight request completes, send `pending` if it is set. No timers are needed, the final value always goes out, and the rate caps itself at 1/RTT (about 30-45 Hz).
- **Floor of 50 ms between sends** (≤ 20 Hz) per control. Volume steps are 1/100, so 20 updates a second reads as continuous. The floor also spares the slower 128 MB Playbar (p95 47 ms) back-to-back requests. Different players and different controls run in parallel.
- **Drag end**: nothing special. If a send is pending, it is the last value.
- **Discrete steps** (scroll wheel, arrow keys, ± buttons): `SetRelativeVolume`/`SetRelativeGroupVolume`. Each is a single atomic request whose response carries the authoritative `NewVolume`, so there is no read-modify-write race with the phone app. Coalesce queued steps by summing them.
- **Group volume drag**: `SnapshotGroupVolume` once at drag start, then coalesced `SetGroupVolume`. The member sliders follow from their RenderingControl events.
- **Toggles** (mute, night mode, loudness, shuffle): no coalescing; send on click.

### 10.2 Optimistic UI with reconciliation

Each control holds `confirmed: T` (last device truth), `shown: T`, and a `quiet_until:
Instant`.

1. On a user change, set `shown` at once, enqueue the write, and set `quiet_until = now + 500 ms`. Refresh `quiet_until` on every send.
2. While `now < quiet_until` or a send is in flight or pending, an inbound event or poll for that control updates `confirmed` but not `shown`. The echo events (14-47 ms after each write) would otherwise make a slider jitter backwards mid-drag.
3. After the quiet window, set `shown = confirmed`. Normally they are already equal. If another controller moved the value meanwhile, the UI snaps to the truth once.
4. On a fault or timeout, set `shown = confirmed` immediately and flash the control. If the fault was a connect timeout, mark the room unreachable and trigger rediscovery.
5. Reconcile toggles the same way. Use the event echo (or the response itself for the relative actions) as the confirmation.

## 11. What was written to the speakers

All writes went to the Library (`.13`, paused, idle). Each sent the value just read. The
Library's volume was 18 before and after.

| Write | Result |
|---|---|
| `SetRelativeVolume Adjustment=0` | 200, `NewVolume=18` |
| `SetVolume DesiredVolume=18` | 200 |
| `SetPlayMode NewPlayMode=NORMAL` | 200 |
| `SetCrossfadeMode CrossfadeMode=0` | 712 (source is Spotify Connect) |
| `ConfigureSleepTimer NewSleepTimerDuration=""` | 200, generation stayed 0 |
| `SnapshotGroupVolume` | 200 |
| `SetRelativeGroupVolume Adjustment=0` | 200, `NewVolume=18` |
| `SetEQ EQType=SubGain DesiredValue=0` | 200 |

GENA subscriptions were made on `.11`, `.13`, `.15` and `.16`, plus one attempt on `.17`
(503). All were unsubscribed or left to expire at the end of the run.

## 12. Unverified

- Track DIDL (`dc:title`/`dc:creator`/`upnp:album`) for a queue, a stream or Spotify Connect while playing. No room was playing music, and starting playback was off-limits.
- The full `CurrentTransportActions` and `r:CurrentValidPlayModes` lists for a queue source.
- Group volume semantics with more than one room, and the effects of `SetAVTransportURI x-rincon:` and `BecomeCoordinatorOfStandaloneGroup`. No grouping writes were sent.
- That HT `SetEQ` writes on the 86.12 Playbar behave like the `SetEQ` exercised on the 98.1 Library (same SCPD).
- That `SubGain`/`SubEnable` written to `.15` reaches the bonded Sub, and that LF/RF balance on the pair master applies to the `RF` Five.
- `ConfigureSleepTimer` with a non-empty duration, and the `H:MM:SS` remaining format while a timer runs.
- Whether macOS re-prompts after each rebuild of an ad-hoc-signed binary, and whether a stable self-signed identity avoids that.
