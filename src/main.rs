//! Portable adaptation of RustGovernor (MIT, Arjit Singh Lodhi).
//! Original CPU sampling and Windows Power API methods retained; installer,
//! persistent tasks, direct plan mutation, cooling controls removed.
use clap::Parser;
use sysinfo::System;
use std::{thread,time::{Duration,Instant,SystemTime,UNIX_EPOCH},path::PathBuf,fs::{self,OpenOptions},io::Write};
use anyhow::{Result,anyhow,bail,Context};
use windows::Win32::System::Power::{GetSystemPowerStatus,SYSTEM_POWER_STATUS,PowerSetActiveScheme,PowerGetActiveScheme};
use windows::core::GUID;
use rust_governor::{Mode,Sample,GovernorState};
#[derive(Parser,Debug)]
#[command(about="Portable AC-only RustGovernor power-plan switcher",version)]
struct Args {
    #[arg(long)] performance: String,
    #[arg(long)] economy: String,
    #[arg(long,default_value_t=0)] seconds:u64,
    #[arg(long)] stop_file:PathBuf,
    #[arg(long)] dry_run:bool,
}
struct PowerManager;
impl PowerManager {
    fn get_active_guid() -> Result<GUID> {
        unsafe {
            let mut ptr: *mut GUID = std::ptr::null_mut();
            if PowerGetActiveScheme(None, &mut ptr) == windows::Win32::Foundation::WIN32_ERROR(0) && !ptr.is_null() { 
                let guid = *ptr;
                let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(ptr as *mut _)));
            Ok(guid) 
        }
        else { Err(anyhow!("Active scheme fail")) 
        }
        }
    }
    fn get_ac_status() -> Result<bool> {
        unsafe {
            let mut s = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut s).is_ok() { Ok(s.ACLineStatus == 1) } 
            else { Err(anyhow!("Power status fail")) }
        }
    }
    fn set_active(guid: &GUID) -> Result<()> {
        let code=unsafe{ PowerSetActiveScheme(None,Some(guid)) };
        if code!=windows::Win32::Foundation::WIN32_ERROR(0) {bail!("PowerSetActiveScheme failed: {:?}",code);}
        if Self::get_active_guid()? != *guid {bail!("Active scheme verification failed");}
        Ok(())
    }
}
fn parse_guid(s:&str)->Result<GUID>{
    let trimmed=s.trim_matches(|c| c=='{' || c=='}');
    let hex=trimmed.replace('-',"");
    if hex.len()!=32 {bail!("Invalid GUID length");}
    Ok(GUID::from_u128(u128::from_str_radix(&hex,16).context("invalid GUID")?))
}
fn log(msg:impl std::fmt::Display){let now=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();println!("[{now}] {msg}");}
struct InstanceLock { path:PathBuf, file:Option<fs::File> }
impl InstanceLock {
    fn acquire()->Result<Self>{
        let exe=std::env::current_exe()?;
        let dir=exe.parent().context("no executable directory")?;
        let path=dir.join("rust-governor.lock");
        let mut file=OpenOptions::new().create_new(true).write(true).open(&path).context("already running or stale rust-governor.lock")?;
        if let Err(e)=writeln!(file,"{}",std::process::id()) {drop(file);let _=fs::remove_file(&path);return Err(e.into());}
        Ok(Self{path,file:Some(file)})
    }
}
impl Drop for InstanceLock{fn drop(&mut self){drop(self.file.take());let _=fs::remove_file(&self.path);}}
struct Restore { original:GUID, last:GUID, enabled:bool }
impl Drop for Restore {
    fn drop(&mut self){
        if self.enabled && self.last!=self.original {
            if let Ok(current)=PowerManager::get_active_guid(){
                if current==self.last {
                    match PowerManager::set_active(&self.original){Ok(())=>log("EXIT restored original plan"),Err(e)=>eprintln!("EXIT restoration failed: {e}")}
                } else {log("EXIT manual plan change preserved");}
            }
        }
    }
}
fn main()->Result<()> {
    let args=Args::parse();
    let high=parse_guid(&args.performance)?;let low=parse_guid(&args.economy)?;
    if high==low {bail!("Power plan IDs must differ");}
    if args.stop_file.exists(){bail!("Stop file already exists; refusing to start");}
    let initial=PowerManager::get_active_guid()?;
    if initial!=high {bail!("Start only from the explicitly nominated performance plan; no changes made");}
    if !PowerManager::get_ac_status()? {bail!(" AC power not connected; no changes made");}
    let _single=InstanceLock::acquire()?;
    let mut guard=Restore{original:initial,last:initial,enabled:!args.dry_run};
    let mut sys=System::new();sys.refresh_cpu_usage();
    let mut governor=GovernorState::new(Mode::Performance);
    let start=Instant::now();let mut last_report=Instant::now();
    log(format!("START mode=Performance dry_run={} duration={}s", args.dry_run,args.seconds));
    loop {
        thread::sleep(Duration::from_secs(1));
        if args.stop_file.exists() || (args.seconds>0 && start.elapsed().as_secs()>=args.seconds){log("STOP controlled");break;}
        if !PowerManager::get_ac_status()? {log("STOP AC disconnected");break;}
        if !args.dry_run && PowerManager::get_active_guid()? != guard.last {log("STOP external/manual power plan change");break;}
        sys.refresh_cpu_usage();
        let cores:Vec<f32>=sys.cpus().iter().map(|c|c.cpu_usage()).collect();
        let s=Sample::from_cores(&cores);
        let old=governor.mode();let next=governor.observe(s);
        if next!=old {
            let target=if next==Mode::Performance{high}else{low};
            if !args.dry_run {
                // Retain the last verified plan on a failed switch; if the API partially
                // succeeded, record the target so the guard can restore. Honor unrelated manual changes.
                if let Err(error)=PowerManager::set_active(&target){
                    if let Ok(current)=PowerManager::get_active_guid(){
                        if current==target {guard.last=target;}
                        else if current!=guard.last {guard.enabled=false;}
                    }
                    return Err(error);
                }
                guard.last=target;
            }
            log(format!("SWITCH {:?}->{:?} {:?}",old,next,s));
        }
        if last_report.elapsed()>=Duration::from_secs(5){log(format!("STATUS {:?} {:?}",next,s));last_report=Instant::now();}
    }
    Ok(())
}
