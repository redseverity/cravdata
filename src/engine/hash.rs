use digest::Digest;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};
use std::thread;
use std::time::Instant;

const CHECKPOINT_BATCH: u128 = 50_000;

#[derive(Debug, Clone)]
pub struct HashSearchConfig {
    pub algorithm: String, pub target: String, pub charset: String,
    pub min_len: usize, pub max_len: usize, pub threads: usize,
    pub checkpoint_path: Option<String>,
}
#[derive(Debug)]
pub struct HashSearchReport {
    pub found: Option<String>, pub tested: u128, pub keyspace: u128,
    pub elapsed_nanos: u128, pub workers: usize, pub limit_reached: bool,
    pub resumed_from: u128,
}
#[derive(Debug)]
pub enum HashSearchError { Invalid(String), Overflow, WorkerPanicked, Io(String), CheckpointFormat, CheckpointMismatch }
impl std::fmt::Display for HashSearchError {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
        match self {
            Self::Invalid(s)=>f.write_str(s),
            Self::Overflow=>f.write_str("keyspace exceeds u128 capacity"),
            Self::WorkerPanicked=>f.write_str("search worker panicked"),
            Self::Io(s)=>write!(f,"checkpoint I/O error: {s}"),
            Self::CheckpointFormat=>f.write_str("checkpoint file is invalid or corrupted"),
            Self::CheckpointMismatch=>f.write_str("checkpoint parameters do not match this search (algorithm, target, charset or lengths)"),
        }
    }
}
impl std::error::Error for HashSearchError {}

pub fn search(c:&HashSearchConfig)->Result<HashSearchReport,HashSearchError>{
    let chars:Vec<char>=c.charset.chars().collect();
    if chars.is_empty() || c.min_len==0 || c.min_len>c.max_len { return Err(HashSearchError::Invalid("invalid charset or length range".into())); }
    let mut uniq=chars.clone(); uniq.sort_unstable(); uniq.dedup();
    if uniq.len()!=chars.len(){return Err(HashSearchError::Invalid("charset contains duplicate symbols".into()));}
    if !matches!(c.algorithm.as_str(),"md5"|"sha1"|"sha224"|"sha256"|"sha384"|"sha512") {
        return Err(HashSearchError::Invalid("unsupported hash algorithm".into()));
    }
    let mut total=0u128; let mut power=1u128;
    for len in 1..=c.max_len { power=power.checked_mul(chars.len() as u128).ok_or(HashSearchError::Overflow)?; if len>=c.min_len {total=total.checked_add(power).ok_or(HashSearchError::Overflow)?;} }
    let limit=total;
    let workers=c.threads.max(1).min(256);
    let checkpoint=c.checkpoint_path.as_deref().map(PathBuf::from);
    let mut next=if let Some(path)=checkpoint.as_deref() {
        if path.exists() { load_checkpoint(path,c,total)? } else { 0 }
    } else { 0 };
    if next>total {return Err(HashSearchError::CheckpointFormat);}
    let resumed_from=next;
    let started=Instant::now();
    let mut found_result=None;
    let mut tested_this_run=0u128;

    while next<limit {
        let end=if checkpoint.is_some() { next.saturating_add(CHECKPOINT_BATCH).min(limit) } else { limit };
        let stop=AtomicBool::new(false);
        let found=Mutex::new(None::<String>);
        let batch_workers=workers.min((end-next) as usize).max(1);
        let batch_tested=thread::scope(|scope|{
            let mut handles=Vec::new();
            for w in 0..batch_workers {
                let start=next+(end-next)*w as u128/batch_workers as u128;
                let worker_end=next+(end-next)*(w+1) as u128/batch_workers as u128;
                let chars=&chars; let stop=&stop; let found=&found; let algorithm=&c.algorithm; let target=&c.target;
                handles.push(scope.spawn(move||{
                    let mut count=0u128;
                    for idx in start..worker_end {
                        if stop.load(Ordering::Relaxed){break;}
                        let candidate=decode(idx,chars,c.min_len,c.max_len);
                        let digest=hash(algorithm,candidate.as_bytes()).expect("algorithm validated");
                        count+=1;
                        if digest.eq_ignore_ascii_case(target) {
                            let mut slot=found.lock().unwrap_or_else(|e|e.into_inner());
                            if slot.is_none(){*slot=Some(candidate);stop.store(true,Ordering::Relaxed);}
                            break;
                        }
                    }
                    count
                }));
            }
            let mut count=0u128;
            for h in handles {count=count.checked_add(h.join().map_err(|_|HashSearchError::WorkerPanicked)?).ok_or(HashSearchError::Overflow)?;}
            Ok::<u128,HashSearchError>(count)
        })?;
        tested_this_run=tested_this_run.checked_add(batch_tested).ok_or(HashSearchError::Overflow)?;
        found_result=found.into_inner().unwrap_or_else(|e|e.into_inner());
        if found_result.is_some(){break;}
        next=end;
        if let Some(path)=checkpoint.as_deref(){save_checkpoint(path,c,total,next)?;}
    }

    let total_tested=resumed_from.checked_add(tested_this_run).ok_or(HashSearchError::Overflow)?;
    if let Some(path)=checkpoint.as_deref() {
        if found_result.is_some() || next>=total { remove_checkpoint(path); }
        else { save_checkpoint(path,c,total,next)?; }
    }
    let limit_reached=false;
    Ok(HashSearchReport{
        found:found_result,tested:total_tested,keyspace:total,
        elapsed_nanos:started.elapsed().as_nanos(),workers,
        limit_reached,
        resumed_from,
    })
}

fn checkpoint_contents(c:&HashSearchConfig,total:u128,next:u128)->String {
    format!("CRAVDATA_CHECKPOINT_1\n{total}\n{next}\n{}\n{}\n{}\n{}\n{}\n",
        hex_encode(c.algorithm.as_bytes()),hex_encode(c.target.as_bytes()),
        hex_encode(c.charset.as_bytes()),c.min_len,c.max_len)
}
fn save_checkpoint(path:&Path,c:&HashSearchConfig,total:u128,next:u128)->Result<(),HashSearchError>{
    let mut tmp=path.as_os_str().to_os_string();tmp.push(".tmp");let tmp=PathBuf::from(tmp);
    let data=checkpoint_contents(c,total,next);
    let mut file=OpenOptions::new().create(true).truncate(true).write(true).open(&tmp).map_err(io_error)?;
    file.write_all(data.as_bytes()).map_err(io_error)?;
    file.sync_all().map_err(io_error)?;
    fs::rename(&tmp,path).map_err(io_error)?;
    if let Some(parent)=path.parent().filter(|p|!p.as_os_str().is_empty()) {
        if let Ok(dir)=File::open(parent){let _=dir.sync_all();}
    }
    Ok(())
}
fn load_checkpoint(path:&Path,c:&HashSearchConfig,total:u128)->Result<u128,HashSearchError>{
    let mut data=String::new();File::open(path).map_err(io_error)?.read_to_string(&mut data).map_err(io_error)?;
    let lines:Vec<&str>=data.lines().collect();
    if lines.len()!=8 || lines[0]!="CRAVDATA_CHECKPOINT_1" {return Err(HashSearchError::CheckpointFormat);}
    let stored_total=lines[1].parse::<u128>().map_err(|_|HashSearchError::CheckpointFormat)?;
    let next=lines[2].parse::<u128>().map_err(|_|HashSearchError::CheckpointFormat)?;
    let algorithm=hex_decode(lines[3])?;let target=hex_decode(lines[4])?;let charset=hex_decode(lines[5])?;
    let min=lines[6].parse::<usize>().map_err(|_|HashSearchError::CheckpointFormat)?;
    let max=lines[7].parse::<usize>().map_err(|_|HashSearchError::CheckpointFormat)?;
    if stored_total!=total || algorithm!=c.algorithm || target!=c.target || charset!=c.charset || min!=c.min_len || max!=c.max_len {
        return Err(HashSearchError::CheckpointMismatch);
    }
    if next>total{return Err(HashSearchError::CheckpointFormat);}
    Ok(next)
}
fn remove_checkpoint(path:&Path){
    let _=fs::remove_file(path);
    let mut tmp=path.as_os_str().to_os_string();tmp.push(".tmp");let _=fs::remove_file(PathBuf::from(tmp));
}
fn io_error(e:std::io::Error)->HashSearchError{HashSearchError::Io(e.to_string())}
fn hex_encode(bytes:&[u8])->String{bytes.iter().map(|b|format!("{b:02x}")).collect()}
fn hex_decode(value:&str)->Result<String,HashSearchError>{
    if value.len()%2!=0{return Err(HashSearchError::CheckpointFormat);}
    let mut bytes=Vec::with_capacity(value.len()/2);
    for pair in value.as_bytes().chunks_exact(2){
        let s=std::str::from_utf8(pair).map_err(|_|HashSearchError::CheckpointFormat)?;
        bytes.push(u8::from_str_radix(s,16).map_err(|_|HashSearchError::CheckpointFormat)?);
    }
    String::from_utf8(bytes).map_err(|_|HashSearchError::CheckpointFormat)
}

fn decode(mut index:u128,chars:&[char],min:usize,max:usize)->String{
    let base=chars.len() as u128;
    let mut len=min;
    loop { let count=base.pow(len as u32); if index<count {break;} index-=count; len+=1; if len>max{return String::new();} }
    let mut out=vec![chars[0];len];
    for pos in (0..len).rev(){out[pos]=chars[(index%base) as usize];index/=base;}
    out.into_iter().collect()
}
fn hash(algorithm:&str,data:&[u8])->Option<String>{
    let bytes:Vec<u8>=match algorithm {
        "md5"=>md5::Md5::digest(data).to_vec(),
        "sha1"=>sha1::Sha1::digest(data).to_vec(),
        "sha224"=>sha2::Sha224::digest(data).to_vec(),
        "sha256"=>sha2::Sha256::digest(data).to_vec(),
        "sha384"=>sha2::Sha384::digest(data).to_vec(),
        "sha512"=>sha2::Sha512::digest(data).to_vec(),
        _=>return None,
    };
    Some(hex_encode(&bytes))
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::time::{SystemTime,UNIX_EPOCH};
    fn config(_unlimited:bool)->HashSearchConfig{HashSearchConfig{algorithm:"md5".into(),target:"00000000000000000000000000000000".into(),charset:"ab".into(),min_len:1,max_len:3,threads:2,checkpoint_path:None}}
    fn temp_path()->PathBuf{std::env::temp_dir().join(format!("cravdata-checkpoint-{}-{}.state",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()))}
    #[test] fn finds_known_sha256(){let r=search(&HashSearchConfig{algorithm:"sha256".into(),target:"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),charset:"abc".into(),min_len:1,max_len:3,threads:2,checkpoint_path:None}).unwrap();assert_eq!(r.found.as_deref(),Some("abc"));}
    #[test] fn hash_search_is_unlimited_by_default(){let r=search(&config(true)).unwrap();assert!(r.found.is_none());assert!(!r.limit_reached);assert_eq!(r.tested,14);}
    #[test] fn checkpoint_resumes_and_validates_configuration(){
        let path=temp_path();let mut c=config(false);c.checkpoint_path=Some(path.to_string_lossy().into_owned());
        save_checkpoint(&path,&c,14,3).unwrap();assert!(path.exists());
        let second=search(&c).unwrap();assert_eq!(second.resumed_from,3);assert_eq!(second.tested,14);assert!(!path.exists());
    }
    #[test] fn checkpoint_rejects_changed_charset(){
        let path=temp_path();let mut c=config(false);c.checkpoint_path=Some(path.to_string_lossy().into_owned());
        save_checkpoint(&path,&c,14,3).unwrap();c.charset="xyz".into();
        assert!(matches!(search(&c),Err(HashSearchError::CheckpointMismatch)));remove_checkpoint(&path);
    }
}
