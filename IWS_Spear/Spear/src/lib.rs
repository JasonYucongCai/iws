#![forbid(unsafe_code)]

use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use futures_util::StreamExt;
use iws_agent_tools::{ReplayPolicy, ToolDescriptor, ToolFault, ToolProvider};
use reqwest::{Client, header::LOCATION, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

pub const FETCH_PUBLIC_SAMPLE_TOOL_ID: &str = "spear.fetch_public_sample";
pub const MAX_RESPONSE_BYTES: usize = 5 * 1024 * 1024;
const MAX_REQUEST_BYTES: usize = 4096;
const MAX_RESULT_BYTES: usize = 128 * 1024;
const MAX_REDIRECTS: usize = 5;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum PublicSample {
    #[serde(rename = "bls_cpi_2024")]
    BlsCpi2024,
    #[serde(rename = "qcew_ca_2024_q1")]
    QcewCa2024Q1,
    #[serde(rename = "owid_life_expectancy")]
    OwidLifeExpectancy,
}

impl PublicSample {
    const fn id(self) -> &'static str {
        match self {
            Self::BlsCpi2024 => "bls_cpi_2024",
            Self::QcewCa2024Q1 => "qcew_ca_2024_q1",
            Self::OwidLifeExpectancy => "owid_life_expectancy",
        }
    }

    const fn url(self) -> &'static str {
        match self {
            Self::BlsCpi2024 => {
                "https://api.bls.gov/publicAPI/v2/timeseries/data/CUUR0000SA0?startyear=2024&endyear=2024"
            }
            Self::QcewCa2024Q1 => "https://data.bls.gov/cew/data/api/2024/1/area/06000.csv",
            Self::OwidLifeExpectancy => "https://ourworldindata.org/grapher/life-expectancy.csv",
        }
    }

    const fn extension(self) -> &'static str {
        match self {
            Self::BlsCpi2024 => "json",
            Self::QcewCa2024Q1 | Self::OwidLifeExpectancy => "csv",
        }
    }

    fn allowed_hosts(self) -> &'static [&'static str] {
        match self {
            Self::BlsCpi2024 => &["api.bls.gov"],
            Self::QcewCa2024Q1 => &["data.bls.gov"],
            Self::OwidLifeExpectancy => &["ourworldindata.org", "www.ourworldindata.org"],
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FetchRequest {
    dataset: PublicSample,
}

#[derive(Serialize)]
struct CaptureMetadata {
    path: String,
    metadata_path: String,
    format: &'static str,
    bytes: usize,
    sha256: String,
}

pub struct SpearTools {
    spear_root: PathBuf,
    client: Client,
    descriptors: Vec<ToolDescriptor>,
}

impl SpearTools {
    pub fn new(spear_root: PathBuf) -> Result<Self, String> {
        let client = Client::builder()
            .user_agent("IWS-Spear/0.1.0")
            .timeout(Duration::from_secs(30))
            .redirect(Policy::none())
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            spear_root,
            client,
            descriptors: vec![ToolDescriptor {
                tool_id: FETCH_PUBLIC_SAMPLE_TOOL_ID.to_owned(),
                version: "1".to_owned(),
                description: concat!(
                    "Fetch and validate one fixed, public Spear sample (BLS CPI 2024, ",
                    "California QCEW 2024 Q1, or OWID life expectancy), then save the ",
                    "unchanged response and SHA-256 provenance locally. No URL or date ",
                    "is accepted from the caller. This performs a network request and writes a capture."
                )
                .to_owned(),
                request_schema: json!({
                    "type":"object",
                    "required":["dataset"],
                    "properties":{
                        "dataset":{"enum":["bls_cpi_2024","qcew_ca_2024_q1","owid_life_expectancy"]}
                    },
                    "additionalProperties":false
                }),
                result_schema: json!({
                    "type":"object",
                    "required":["dataset","source_url","retrieved_at_unix_ms","record_count","data","capture"],
                    "properties":{
                        "dataset":{"type":"string"},
                        "source_url":{"type":"string"},
                        "retrieved_at_unix_ms":{"type":"integer","minimum":0},
                        "record_count":{"type":"integer","minimum":0},
                        "data":{"type":"object"},
                        "capture":{"type":"object"},
                        "attribution_note":{"type":"string"}
                    },
                    "additionalProperties":false
                }),
                authority_scope: "spear:public_fetch_and_capture".to_owned(),
                replay_policy: ReplayPolicy::NonIdempotent,
            }],
        })
    }

    async fn download(&self, sample: PublicSample) -> Result<(Vec<u8>, String), ToolFault> {
        let initial = Url::parse(sample.url()).map_err(|_| ToolFault::ExecutionFailed)?;
        let mut current = initial;
        for redirect_count in 0..=MAX_REDIRECTS {
            let response = self
                .client
                .get(current.clone())
                .send()
                .await
                .map_err(|_| ToolFault::ExecutionFailed)?;
            if response.status().is_redirection() {
                if redirect_count == MAX_REDIRECTS {
                    return Err(ToolFault::ExecutionFailed);
                }
                let location = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or(ToolFault::ExecutionFailed)?;
                let next = current
                    .join(location)
                    .map_err(|_| ToolFault::ExecutionFailed)?;
                if next.scheme() != "https"
                    || !next
                        .host_str()
                        .is_some_and(|host| sample.allowed_hosts().contains(&host))
                {
                    return Err(ToolFault::ExecutionFailed);
                }
                current = next;
                continue;
            }

            let response = response
                .error_for_status()
                .map_err(|_| ToolFault::ExecutionFailed)?;
            if response
                .content_length()
                .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
            {
                return Err(ToolFault::LimitExceeded);
            }
            let mut stream = response.bytes_stream();
            let mut bytes = Vec::new();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|_| ToolFault::ExecutionFailed)?;
                if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                    return Err(ToolFault::LimitExceeded);
                }
                bytes.extend_from_slice(&chunk);
            }
            return Ok((bytes, current.to_string()));
        }
        Err(ToolFault::ExecutionFailed)
    }

    fn save_capture(
        &self,
        sample: PublicSample,
        source_url: &str,
        retrieved_at_unix_ms: u64,
        bytes: &[u8],
        sha256: &str,
    ) -> Result<CaptureMetadata, ToolFault> {
        let directory = self
            .spear_root
            .join("runtime")
            .join("captures")
            .join(sample.id());
        fs::create_dir_all(&directory).map_err(|_| ToolFault::ExecutionFailed)?;

        let capture_id = format!("{retrieved_at_unix_ms}-{}", Uuid::new_v4().simple());
        let filename = format!("{capture_id}.{}", sample.extension());
        let raw_path = directory.join(&filename);
        let metadata_path = directory.join(format!("{capture_id}.metadata.json"));
        write_new(&raw_path, bytes)?;

        let relative_path = format!("runtime/captures/{}/{filename}", sample.id());
        let relative_metadata_path = format!(
            "runtime/captures/{}/{}.metadata.json",
            sample.id(),
            capture_id
        );
        let metadata = json!({
            "format":"iws.spear.capture.v1",
            "dataset":sample.id(),
            "source_url":source_url,
            "retrieved_at_unix_ms":retrieved_at_unix_ms,
            "content_type":match sample.extension() { "json" => "application/json", _ => "text/csv" },
            "bytes":bytes.len(),
            "sha256":sha256,
            "attribution_note":"Review the source and underlying dataset terms before redistribution."
        });
        let metadata_bytes =
            serde_json::to_vec_pretty(&metadata).map_err(|_| ToolFault::InvalidResult)?;
        write_new(&metadata_path, &metadata_bytes)?;

        Ok(CaptureMetadata {
            path: relative_path,
            metadata_path: relative_metadata_path,
            format: sample.extension(),
            bytes: bytes.len(),
            sha256: sha256.to_owned(),
        })
    }
}

#[async_trait]
impl ToolProvider for SpearTools {
    fn descriptors(&self) -> &[ToolDescriptor] {
        &self.descriptors
    }

    async fn invoke(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault> {
        if tool_id != FETCH_PUBLIC_SAMPLE_TOOL_ID {
            return Err(ToolFault::NotFound);
        }
        let request_bytes = serde_json::to_vec(&request).map_err(|_| ToolFault::InvalidRequest)?;
        if request_bytes.len() > MAX_REQUEST_BYTES {
            return Err(ToolFault::LimitExceeded);
        }
        let request: FetchRequest =
            serde_json::from_value(request).map_err(|_| ToolFault::InvalidRequest)?;
        let (raw, source_url) = self.download(request.dataset).await?;
        let (data, record_count) = parse_sample(request.dataset, &raw)?;
        let retrieved_at_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| ToolFault::ExecutionFailed)?
            .as_millis()
            .try_into()
            .map_err(|_| ToolFault::LimitExceeded)?;
        let digest = format!("{:x}", Sha256::digest(&raw));
        let capture = self.save_capture(
            request.dataset,
            &source_url,
            retrieved_at_unix_ms,
            &raw,
            &digest,
        )?;
        let result = json!({
            "dataset":request.dataset.id(),
            "source_url":source_url,
            "retrieved_at_unix_ms":retrieved_at_unix_ms,
            "record_count":record_count,
            "data":data,
            "capture":capture,
            "attribution_note":"Review the source and underlying dataset terms before redistribution."
        });
        if serde_json::to_vec(&result)
            .map_err(|_| ToolFault::InvalidResult)?
            .len()
            > MAX_RESULT_BYTES
        {
            return Err(ToolFault::LimitExceeded);
        }
        Ok(result)
    }
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), ToolFault> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| ToolFault::ExecutionFailed)?;
    file.write_all(bytes)
        .map_err(|_| ToolFault::ExecutionFailed)
}

fn parse_sample(sample: PublicSample, bytes: &[u8]) -> Result<(Value, usize), ToolFault> {
    match sample {
        PublicSample::BlsCpi2024 => parse_bls_cpi(bytes),
        PublicSample::QcewCa2024Q1 => parse_qcew(bytes),
        PublicSample::OwidLifeExpectancy => parse_owid(bytes),
    }
}

#[derive(Deserialize)]
struct BlsResponse {
    status: String,
    #[serde(default)]
    message: Vec<String>,
    #[serde(rename = "Results")]
    results: BlsResults,
}

#[derive(Deserialize)]
struct BlsResults {
    series: Vec<BlsSeries>,
}

#[derive(Deserialize)]
struct BlsSeries {
    #[serde(rename = "seriesID")]
    series_id: String,
    data: Vec<BlsDatum>,
}

#[derive(Deserialize)]
struct BlsDatum {
    year: String,
    period: String,
    #[serde(rename = "periodName")]
    period_name: String,
    value: String,
    #[serde(default)]
    footnotes: Vec<Value>,
}

fn parse_bls_cpi(bytes: &[u8]) -> Result<(Value, usize), ToolFault> {
    let response: BlsResponse =
        serde_json::from_slice(bytes).map_err(|_| ToolFault::InvalidResult)?;
    if response.status != "REQUEST_SUCCEEDED" || !response.message.is_empty() {
        return Err(ToolFault::InvalidResult);
    }
    let mut matching = response
        .results
        .series
        .into_iter()
        .filter(|series| series.series_id == "CUUR0000SA0");
    let series = matching.next().ok_or(ToolFault::InvalidResult)?;
    if matching.next().is_some() {
        return Err(ToolFault::InvalidResult);
    }
    let mut seen = [false; 12];
    let mut observations = Vec::with_capacity(12);
    for datum in series.data {
        if datum.year != "2024" {
            return Err(ToolFault::InvalidResult);
        }
        if datum.period == "M13" {
            continue;
        }
        let month = datum
            .period
            .strip_prefix('M')
            .and_then(|month| month.parse::<usize>().ok())
            .filter(|month| (1..=12).contains(month))
            .ok_or(ToolFault::InvalidResult)?;
        let value = datum
            .value
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or(ToolFault::InvalidResult)?;
        if seen[month - 1] {
            return Err(ToolFault::InvalidResult);
        }
        seen[month - 1] = true;
        observations.push((
            month,
            json!({
                "period":format!("2024-M{month:02}"),
                "period_name":datum.period_name,
                "value_raw":datum.value,
                "value_numeric":value,
                "footnotes":datum.footnotes
            }),
        ));
    }
    if !seen.into_iter().all(|value| value) {
        return Err(ToolFault::InvalidResult);
    }
    observations.sort_by_key(|(month, _)| *month);
    Ok((
        json!({
            "series_id":"CUUR0000SA0",
            "unit":"index, 1982-1984=100",
            "observations":observations.into_iter().map(|(_, row)| row).collect::<Vec<_>>()
        }),
        12,
    ))
}

fn parse_qcew(bytes: &[u8]) -> Result<(Value, usize), ToolFault> {
    let mut reader = csv::ReaderBuilder::new().from_reader(bytes);
    let headers = reader
        .headers()
        .map_err(|_| ToolFault::InvalidResult)?
        .clone();
    let required = [
        "area_fips",
        "own_code",
        "industry_code",
        "agglvl_code",
        "size_code",
        "year",
        "qtr",
        "disclosure_code",
        "month1_emplvl",
        "month2_emplvl",
        "month3_emplvl",
    ];
    let indices = required
        .iter()
        .map(|column| headers.iter().position(|header| header == *column))
        .collect::<Option<Vec<_>>>()
        .ok_or(ToolFault::InvalidResult)?;
    let mut matching = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|_| ToolFault::InvalidResult)?;
        let field = |name: &str| -> Result<&str, ToolFault> {
            let index = required
                .iter()
                .position(|column| *column == name)
                .ok_or(ToolFault::InvalidResult)?;
            record.get(indices[index]).ok_or(ToolFault::InvalidResult)
        };
        if field("area_fips")? == "06000"
            && field("own_code")? == "0"
            && field("industry_code")? == "10"
            && field("agglvl_code")? == "50"
            && field("size_code")? == "0"
            && field("year")? == "2024"
            && field("qtr")? == "1"
        {
            matching.push((
                field("disclosure_code")?.trim().to_owned(),
                field("month1_emplvl")?.parse::<i64>(),
                field("month2_emplvl")?.parse::<i64>(),
                field("month3_emplvl")?.parse::<i64>(),
            ));
        }
    }
    if matching.len() != 1 {
        return Err(ToolFault::InvalidResult);
    }
    let (disclosure, month1, month2, month3) = matching.remove(0);
    if !disclosure.is_empty() {
        return Err(ToolFault::InvalidResult);
    }
    let month1 = month1.map_err(|_| ToolFault::InvalidResult)?;
    let month2 = month2.map_err(|_| ToolFault::InvalidResult)?;
    let month3 = month3.map_err(|_| ToolFault::InvalidResult)?;
    let average = (month1 + month2 + month3) as f64 / 3.0;
    Ok((
        json!({
            "area_fips":"06000",
            "period":"2024-Q1",
            "ownership_code":"0",
            "industry_code":"10",
            "disclosure_code":"",
            "monthly_employment":[month1,month2,month3],
            "average_monthly_employment":average,
            "calculation":"arithmetic mean of the three published monthly employment values"
        }),
        1,
    ))
}

fn parse_owid(bytes: &[u8]) -> Result<(Value, usize), ToolFault> {
    let mut reader = csv::ReaderBuilder::new().from_reader(bytes);
    let headers = reader
        .headers()
        .map_err(|_| ToolFault::InvalidResult)?
        .clone();
    let required = ["Entity", "Code", "Year", "Life expectancy"];
    let indices = required
        .iter()
        .map(|column| headers.iter().position(|header| header == *column))
        .collect::<Option<Vec<_>>>()
        .ok_or(ToolFault::InvalidResult)?;
    let mut latest = BTreeMap::<String, (i32, f64, String)>::new();
    let mut selected_count = 0;
    for record in reader.records() {
        let record = record.map_err(|_| ToolFault::InvalidResult)?;
        let field = |index: usize| record.get(indices[index]).ok_or(ToolFault::InvalidResult);
        let code = field(1)?;
        if code != "USA" && code != "CHN" {
            continue;
        }
        let year = field(2)?
            .parse::<i32>()
            .map_err(|_| ToolFault::InvalidResult)?;
        let value = field(3)?
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value > 0.0)
            .ok_or(ToolFault::InvalidResult)?;
        selected_count += 1;
        if latest
            .get(code)
            .is_none_or(|(current_year, _, _)| year > *current_year)
        {
            latest.insert(code.to_owned(), (year, value, field(0)?.to_owned()));
        }
    }
    if !latest.contains_key("USA") || !latest.contains_key("CHN") {
        return Err(ToolFault::InvalidResult);
    }
    let observations = latest
        .into_iter()
        .map(|(code, (year, value, entity))| {
            json!({"code":code,"entity":entity,"year":year,"life_expectancy_years":value})
        })
        .collect::<Vec<_>>();
    Ok((
        json!({
            "metric":"life expectancy at birth",
            "unit":"years",
            "latest_by_country":observations,
            "compare_same_year":observations_years_match(&observations)
        }),
        selected_count,
    ))
}

fn observations_years_match(observations: &[Value]) -> bool {
    observations.first().and_then(|first| first.get("year"))
        == observations.get(1).and_then(|second| second.get("year"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bls_monthly_series_and_excludes_annual_average() {
        let mut data = (1..=12)
            .map(|month| {
                json!({
                    "year":"2024",
                    "period":format!("M{month:02}"),
                    "periodName":format!("month-{month}"),
                    "value":if month == 1 { "308.417" } else { "310.000" },
                    "footnotes":[]
                })
            })
            .collect::<Vec<_>>();
        data.push(json!({"year":"2024","period":"M13","periodName":"Annual","value":"310.000","footnotes":[]}));
        let bytes = serde_json::to_vec(&json!({
            "status":"REQUEST_SUCCEEDED",
            "message":[],
            "Results":{"series":[{"seriesID":"CUUR0000SA0","data":data}]}
        }))
        .unwrap();

        let (result, count) = parse_bls_cpi(&bytes).unwrap();
        assert_eq!(count, 12);
        assert_eq!(result["observations"][0]["period"], "2024-M01");
        assert_eq!(result["observations"][0]["value_numeric"], 308.417);
    }

    #[test]
    fn accepts_the_exact_dataset_ids_exposed_by_the_workbench() {
        for dataset in ["bls_cpi_2024", "qcew_ca_2024_q1", "owid_life_expectancy"] {
            assert!(
                serde_json::from_value::<FetchRequest>(json!({"dataset":dataset})).is_ok(),
                "dataset ID was rejected: {dataset}"
            );
        }
    }

    #[test]
    fn selects_only_the_documented_qcew_total_row() {
        let csv = concat!(
            "area_fips,own_code,industry_code,agglvl_code,size_code,year,qtr,disclosure_code,month1_emplvl,month2_emplvl,month3_emplvl\n",
            "06000,0,10,50,0,2024,1,,18001362,18017514,18052861\n",
            "06000,5,10,50,0,2024,1,,1,1,1\n"
        );
        let (result, count) = parse_qcew(csv.as_bytes()).unwrap();
        assert_eq!(count, 1);
        assert_eq!(result["area_fips"], "06000");
        assert_eq!(
            result["average_monthly_employment"],
            18_023_912.333333332_f64
        );
    }

    #[test]
    fn filters_owid_to_country_codes_and_reports_latest_years() {
        let csv = concat!(
            "Entity,Code,Year,Life expectancy\n",
            "United States,USA,2022,77.4\n",
            "United States,USA,2023,77.5\n",
            "China,CHN,2022,78.0\n",
            "China,CHN,2023,78.2\n",
            "Afghanistan,AFG,2023,62.9\n"
        );
        let (result, count) = parse_owid(csv.as_bytes()).unwrap();
        assert_eq!(count, 4);
        assert_eq!(result["latest_by_country"].as_array().unwrap().len(), 2);
        assert_eq!(result["compare_same_year"], true);
    }

    #[test]
    fn writes_raw_capture_and_metadata_without_overwriting() {
        let directory = tempfile::tempdir().unwrap();
        let tools = SpearTools::new(directory.path().to_path_buf()).unwrap();
        let bytes = b"unchanged source bytes";
        let digest = format!("{:x}", Sha256::digest(bytes));
        let capture = tools
            .save_capture(
                PublicSample::BlsCpi2024,
                PublicSample::BlsCpi2024.url(),
                1,
                bytes,
                &digest,
            )
            .unwrap();
        let raw_path = directory.path().join(capture.path.replace('/', "\\"));
        assert_eq!(fs::read(raw_path).unwrap(), bytes);
        assert_eq!(capture.sha256, digest);
        assert!(
            directory
                .path()
                .join(capture.metadata_path.replace('/', "\\"))
                .is_file()
        );
    }

    #[tokio::test]
    async fn rejects_arbitrary_urls_and_marks_fetch_as_non_idempotent() {
        let directory = tempfile::tempdir().unwrap();
        let tools = SpearTools::new(directory.path().to_path_buf()).unwrap();
        assert_eq!(
            tools
                .invoke(
                    FETCH_PUBLIC_SAMPLE_TOOL_ID,
                    json!({"dataset":"owid_life_expectancy","url":"https://example.com"})
                )
                .await,
            Err(ToolFault::InvalidRequest)
        );
        assert_eq!(
            tools.descriptors()[0].replay_policy,
            ReplayPolicy::NonIdempotent
        );
    }
}
