use crate::cli::Mode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode, pub min: i32, pub max: i32, pub threads: i32,
    pub verbose: bool, pub charset: Option<String>, pub iteration_limit: u64,
    pub checkpoint_path: Option<String>,
    pub hash: HashSettings, pub file: FileSettings,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashSettings { pub md5: bool, pub target_hash: Option<String>, pub algorithm: String }
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileSettings { pub target_file: Option<String> }
impl Default for Settings {
    fn default()->Self{Self{mode:Mode::Default,min:1,max:3,threads:1,verbose:false,charset:None,iteration_limit:1_000_000,checkpoint_path:None,hash:HashSettings{md5:false,target_hash:None,algorithm:"md5".into()},file:FileSettings::default()}}
}
impl Settings {
    pub fn validate(&self)->Result<(),String>{
        if self.min>self.max{return Err(format!("[!] --min ({}) cannot exceed --max ({}).",self.min,self.max));}
        if self.checkpoint_path.is_some() && !matches!(self.mode,Mode::Hash|Mode::File|Mode::Pdf){return Err("[!] --checkpoint is only valid in hash, file and PDF modes.".into());}
        if self.charset.as_deref().is_none_or(str::is_empty){return Err("[!] Missing required option '--charset / -c'.".into());}
        let chars:Vec<char>=self.charset.as_deref().unwrap_or_default().chars().collect();let mut unique=chars.clone();unique.sort_unstable();unique.dedup();
        if chars.len()!=unique.len(){return Err("[!] Charset contains duplicate symbols.".into());}
        if matches!(self.mode,Mode::File|Mode::Pdf) && self.file.target_file.as_deref().is_none_or(str::is_empty){return Err("[!] File and PDF modes require a target file path.".into());}
        if self.mode==Mode::Hash{
            let target=self.hash.target_hash.as_deref().unwrap_or_default();
            if target.is_empty()||!target.bytes().all(|b|b.is_ascii_hexdigit()){return Err("[!] Target hash must be a non-empty hexadecimal digest.".into());}
            if !matches!(self.hash.algorithm.as_str(),"md5"|"sha1"|"sha224"|"sha256"|"sha384"|"sha512"){return Err("[!] Unsupported algorithm. Use md5, sha1, sha224, sha256, sha384 or sha512.".into());}
        }
        Ok(())
    }
}
