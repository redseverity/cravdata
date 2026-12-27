use std::iter::Peekable;
use crate::config::Settings;
use super::Mode;
#[derive(Debug, PartialEq, Eq)]
pub enum CliAction { Help(Mode), Run(Settings) }
pub fn parse<I,S>(args:I)->Result<CliAction,String> where I:IntoIterator<Item=S>,S:Into<String>{
    let mut args=args.into_iter().map(Into::into).peekable();
    let mode=match args.peek().map(String::as_str){Some("hash")=>{args.next();Mode::Hash},Some("file")=>{args.next();Mode::File},Some("pdf")=>{args.next();Mode::Pdf},Some(value) if !value.starts_with('-')=>return Err(format!("[!] Unknown subcommand '{value}'. Try --help.")),_=>Mode::Default};
    let mut s=Settings::default();let mut positional=None;
    while let Some(token)=args.next(){
        if !token.starts_with('-')||token=="-"{if positional.replace(token).is_some(){return Err("[!] Too many positional arguments.".into());}continue;}
        let(flag,inline)=split_option(&token);
        match flag.as_str(){
            "-h"|"--help" if inline.is_none()=>return Ok(CliAction::Help(mode)),
            "-v"|"--verbose" if inline.is_none()=>s.verbose=true,
            "-1"|"--md5" if inline.is_none()=>{s.hash.md5=true;s.hash.algorithm="md5".into();},
            "-m"|"--min"=>s.min=integer(&mut args,inline,&flag,1,10_000)?,
            "-x"|"--max"=>s.max=integer(&mut args,inline,&flag,1,10_000)?,
            "-t"|"--threads"=>s.threads=integer(&mut args,inline,&flag,1,256)?,
            "-c"|"--charset"=>s.charset=Some(string(&mut args,inline,&flag)?),
            "-n"|"--iterations" if mode==Mode::Default=>s.iteration_limit=unsigned(&mut args,inline,&flag)?,
            "--checkpoint" if matches!(mode,Mode::Hash|Mode::File|Mode::Pdf)=>s.checkpoint_path=Some(string(&mut args,inline,&flag)?),
            "-a"|"--algorithm" if mode==Mode::Hash=>s.hash.algorithm=string(&mut args,inline,&flag)?.to_ascii_lowercase(),
            _=>return Err(format!("[!] Unrecognized option '{token}'. Try --help.")),
        }
    }
    match mode{Mode::Default=>if positional.is_some(){return Err("[!] Unexpected positional argument.".into());},Mode::Hash=>s.hash.target_hash=positional,Mode::File|Mode::Pdf=>s.file.target_file=positional}
    if s.hash.md5&&mode!=Mode::Hash{return Err("[!] --md5 is only valid in hash mode.".into());}
    if s.checkpoint_path.is_some()&&!matches!(mode,Mode::Hash|Mode::File|Mode::Pdf){return Err("[!] --checkpoint is only valid in hash, file and PDF modes.".into());}
    s.mode=mode;Ok(CliAction::Run(s))
}
fn split_option(t:&str)->(String,Option<String>){match t.split_once('='){Some((a,b)) if a.starts_with("--")=>(a.into(),Some(b.into())),_=>(t.into(),None)}}
fn take<I:Iterator<Item=String>>(a:&mut Peekable<I>,v:Option<String>,f:&str)->Result<String,String>{v.or_else(||a.next()).filter(|x|!x.is_empty()).ok_or_else(||format!("[!] Option '{f}' requires a value."))}
fn string<I:Iterator<Item=String>>(a:&mut Peekable<I>,v:Option<String>,f:&str)->Result<String,String>{take(a,v,f)}
fn integer<I:Iterator<Item=String>>(a:&mut Peekable<I>,v:Option<String>,f:&str,min:i32,max:i32)->Result<i32,String>{let raw=take(a,v,f)?;let n=raw.parse::<i32>().map_err(|_|format!("[!] Invalid integer for {f}."))?;if !(min..=max).contains(&n){return Err(format!("[!] {f} must be between {min} and {max}."));}Ok(n)}
fn unsigned<I:Iterator<Item=String>>(a:&mut Peekable<I>,v:Option<String>,f:&str)->Result<u64,String>{let raw=take(a,v,f)?;let n=raw.parse::<u64>().map_err(|_|format!("[!] Invalid integer for {f}."))?;if n==0{return Err(format!("[!] {f} must be greater than zero."));}Ok(n)}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn parses_default(){let CliAction::Run(s)=parse(["--charset","abc"]).unwrap()else{panic!()};assert_eq!(s.charset.as_deref(),Some("abc"));}
    #[test]fn parses_hash(){let CliAction::Run(s)=parse(["hash","--algorithm","sha256","--charset","abc","deadbeef"]).unwrap()else{panic!()};assert_eq!(s.hash.algorithm,"sha256");assert_eq!(s.hash.target_hash.as_deref(),Some("deadbeef"));}
    #[test]fn parses_pdf_mode(){let CliAction::Run(s)=parse(["pdf","--charset","ab","--min","1","--max","4","document.pdf"]).unwrap()else{panic!()};assert_eq!(s.mode,Mode::Pdf);assert_eq!(s.file.target_file.as_deref(),Some("document.pdf"));}
    #[test]fn parses_file_checkpoint_path(){let CliAction::Run(s)=parse(["file","--charset","ab","--checkpoint","file.state","sample.zip"]).unwrap()else{panic!()};assert_eq!(s.mode,Mode::File);assert_eq!(s.checkpoint_path.as_deref(),Some("file.state"));}
    #[test]fn parses_checkpoint_path(){let CliAction::Run(s)=parse(["hash","--charset","ab","--checkpoint","state.chk","00"]).unwrap()else{panic!()};assert_eq!(s.checkpoint_path.as_deref(),Some("state.chk"));}
    #[test]fn accepts_max_length_10000(){let CliAction::Run(s)=parse(["hash","--charset","ab","--max","10000","00"]).unwrap()else{panic!()};assert_eq!(s.max,10_000);}
    #[test]fn rejects_max_length_above_10000(){assert!(parse(["hash","--charset","ab","--max","10001","00"]).is_err());}
    #[test]fn unlimited_is_implicit_in_hash_mode(){let CliAction::Run(s)=parse(["hash","--charset","ab","00"]).unwrap()else{panic!()};assert_eq!(s.mode,Mode::Hash);}
    #[test]fn iterations_option_is_not_available_in_hash_mode(){assert!(parse(["hash","--charset","ab","--iterations","10","00"]).is_err());}
    #[test]fn rejects_unknown_and_bad_values(){assert!(parse(["--wat"]).is_err());assert!(parse(["--threads","0"]).is_err());}
}
