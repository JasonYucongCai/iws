# Real-time and frequently updated sources

All entries: **reference-only / catalog-only**, research date 2026-10-14.
No live process, credential, subscription, connector or recording is active.

## Cadence vocabulary

| Label | Meaning | Required evidence |
|---|---|---|
| Streaming | Successive provider-pushed messages | Protocol, sequence, event time, heartbeat and gaps |
| Delayed | Data delivered after a defined lag | Actual contracted delay and source/arrival time |
| Polled | Client periodically asks for current data | Allowed interval, freshness, cursor/cache/limits |
| Release-based | New statistical or operational publication | Calendar, observation period, vintage/corrections |
| Static snapshot | Fixed dataset release | Version and hash, not labeled real-time |

Polling faster does not make the upstream source fresher. Latency is unknown
until documented and measured for the actual product.

## Product/access routes

| ID / domain | Edition / official reference | Product / access / format | Tools and limits |
|---|---|---|---|
| `us.market.licensed` / stocks | USA; [Nasdaq](https://www.nasdaq.com/solutions/nasdaq-market-data), [NYSE](https://www.nyse.com/market-data) | Entitled venue/consolidated product, trades/quotes/depth; vendor protocol/API and delay per contract | Vendor client/decoder; instrument calendars, gaps and recording rights |
| `cn.market.licensed` / stocks | China; [SSE](https://english.sse.com.cn/markets/dataservice/products/), [SZSE](https://www.szse.cn/) | Licensed Level-1/Level-2 or other product; schema/latency per contract | Contracted client; no assumed free real-time feed |
| `us.nws.alerts` / weather | USA; [NWS API](https://www.weather.gov/documentation/services-web-api) | `https://api.weather.gov/alerts/active`; polled JSON/GeoJSON | Identified HTTP client + alert/GeoJSON parser; active-only != full history |
| `us.nws.observations` / weather | USA; [NWS API](https://www.weather.gov/documentation/services-web-api) | `https://api.weather.gov/stations/<station-id>/observations/latest`; polled JSON/GeoJSON | Station/unit/quality parser; latest-only can miss intermediate readings |
| `cn.weather.authorized` / weather | China; [CMA](https://data.cma.cn/), [QWeather](https://dev.qweather.com/en/docs/) | Separate authorized observation/forecast/alert products, actual auth/schema | Provider client; forecast issue/valid times differ from observation time |
| `shared.logistics.carrier` / tracking | USA/shared; [UPS](https://developer.ups.com/), [FedEx](https://developer.fedex.com/) | Account-entitled shipment API/webhook where supported | HTTP/event parser; personal data and account scope |
| `cn.logistics.carrier` / tracking | China; [SF Open Platform](https://open.sf-express.com/) | Authorized shipment/account interface; schema unverified | Contracted client; privacy and retention review |
| `shared.logistics.shipping` / shipping | Shared; [DCSA standards](https://dcsa.org/standards/track-and-trace) plus contracted carrier | Standards specify schemas, not a public global feed | Provider API/event parser; container/location rights |
| `us.aviation.status` / airline | USA/shared; [FlightAware AeroAPI](https://www.flightaware.com/commercial/aeroapi/) | Contracted flight/date/airport product; HTTP API | Flight-ID/timezone parser; coverage, freshness and tier rights |
| `cn.aviation.status` / airline | China; [VariFlight](https://www.variflight.com/) or contracted airline | Actual contracted product/interface; no public endpoint established | Provider parser; code shares, cancellations and mainland coverage |
| `shared.aviation.adsb` / aircraft | Shared; [OpenSky](https://opensky-network.org/), [API docs](https://openskynetwork.github.io/opensky-api/) | Authorized state vectors/time/geographic selection | Geospatial parser; auth/quotas/history vary, not authoritative airline status |
| `shared.news.gdelt` / news discovery | Shared; [GDELT](https://www.gdeltproject.org/) | Named event/document product/query/files; schema per route | JSON/CSV/text metadata parser; discovery does not license article content |
| `shared.news.licensed` / news content | Shared; [Reuters Connect](https://www.reutersconnect.com/) or contracted provider | Licensed language/geography/content/delivery product | Contract-specific parser; copyright and retention rights |
| `us.statistics.releases` / economy | USA; [BEA](usa-bea.md), [BLS](usa-bls.md) | Specific table/series/release API/download | Source-specific parser; scheduled releases, not ticks |
| `cn.statistics.releases` / economy | China; [NBS/PBOC](china.md) | Specific indicator/publication; approved import | Native definitions and revision snapshots |

Every chosen product needs its own complete route record. Do not transfer one
vendor product's limits, delivery format or recording rights to another.
Endpoint examples are references, not tested connections.

## Recording prerequisites

Preserve source route, dataset/product identity, event/period time, provider
publication time if available, ingestion UTC, event/natural key, revision or
cancel relationship, units, quality flags, schema and raw evidence where
permitted. Review recording, retention, redistribution and access first.

Expired alerts, overwritten latest observations, delayed quotes and shipment
updates have different history/gap semantics. See
[recorded-data design](recorded-data.md) and [format mappings](catalog-format.md).
