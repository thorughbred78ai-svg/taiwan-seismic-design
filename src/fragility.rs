
// IDA fragility fitting from caller-supplied collapse intensities.
// Concept reference: international MIT IDA/fragility examples (OpenSeesPy);
// no third-party code copied. This does not run structural simulation.
use axum::{http::StatusCode, response::{IntoResponse, Json}};
use serde::Deserialize;
#[derive(Deserialize)]
pub struct FragilityInput{pub collapse_intensities_g:Vec<f64>,#[serde(default)]pub intensities_g:Vec<f64>}
fn phi(z:f64)->f64{0.5*(1.0+erf(z/std::f64::consts::SQRT_2))}
fn erf(x:f64)->f64{let s=if x<0.0{-1.0}else{1.0};let x=x.abs();let t=1.0/(1.0+0.3275911*x);let y=1.0-((((1.061405429*t-1.453152027)*t+1.421413741)*t-0.284496736)*t+0.254829592)*t*(-x*x).exp();s*y}
pub fn compute(i:&FragilityInput)->Result<serde_json::Value,String>{
 let v=&i.collapse_intensities_g;
 if v.len()<3||v.iter().any(|x|!x.is_finite()||*x<=0.0){return Err("cannot_judge: need >=3 positive finite collapse intensities from IDA".into())}
 let logs:Vec<f64>=v.iter().map(|x|x.ln()).collect();let mu=logs.iter().sum::<f64>()/logs.len() as f64;
 let beta=(logs.iter().map(|x|(x-mu).powi(2)).sum::<f64>()/(logs.len()-1) as f64).sqrt();
 if !beta.is_finite()||beta<=0.0{return Err("cannot_judge: zero dispersion".into())}
 let grid=if i.intensities_g.is_empty(){vec![0.1,0.2,0.3,0.4,0.6,0.8,1.0]}else{i.intensities_g.clone()};
 if grid.iter().any(|x|!x.is_finite()||*x<=0.0){return Err("cannot_judge: intensities must be positive".into())}
 let curve:Vec<_>=grid.iter().map(|x|serde_json::json!({"intensity_g":x,"collapse_probability":phi((x.ln()-mu)/beta)})).collect();
 Ok(serde_json::json!({"method":"lognormal fragility fit to caller-supplied IDA collapse intensities","n":v.len(),"median_collapse_g":mu.exp(),"beta":beta,"curve":curve,"evidence":"caller_supplied","note_zh":"僅擬合使用者提供之IDA倒塌強度，未執行結構模擬，非耐震合格判定，需專業技師最終判斷","note_en":"Fits caller-supplied IDA collapse intensities only; no structural simulation and no compliance judgment; licensed-engineer review required"}))}
pub async fn api_fragility(Json(i):Json<FragilityInput>)->impl IntoResponse{match compute(&i){Ok(v)=>Json(v).into_response(),Err(e)=>(StatusCode::UNPROCESSABLE_ENTITY,Json(serde_json::json!({"status":"cannot_judge","error":e}))).into_response()}}
#[cfg(test)]mod tests{use super::*;#[test]fn fit(){let i=FragilityInput{collapse_intensities_g:vec![0.4,0.5,0.6,0.8],intensities_g:vec![0.55]};let o=compute(&i).unwrap();assert!((o["curve"][0]["collapse_probability"].as_f64().unwrap()-0.5).abs()<0.15);}#[test]fn insufficient(){let i=FragilityInput{collapse_intensities_g:vec![0.5],intensities_g:vec![]};assert!(compute(&i).is_err());}}
