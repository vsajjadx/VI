//! Isolated GPU PSO creation regression. No title code or save data executed.
use vi_shader::emit::{self, host::Host};
use windows::Win32::Graphics::{Direct3D12::*, Dxgi::*};
fn main() -> Result<(),Box<dyn std::error::Error>> {
    let args:Vec<String>=std::env::args().collect();
    let expected=args.get(1).map(String::as_str).unwrap_or("pass");
    let file=std::fs::read(r"G:\VI\cache-native\pipelines\created-shaders.bin")?;
    assert_eq!(&file[..8],b"VICPSHD1");
    let mut at=8;
    let mut found=None;
    while at<file.len(){
        let n=u32::from_le_bytes(file[at..at+4].try_into()?) as usize;
        at+=4;
        let c=&file[at..at+n];
        at+=n;
        if &blake3::hash(c).to_hex()[..16]=="eae3498e6553afa8"{found=Some(c);break;}
    }
    let raw=found.expect("exact failed shader container");
    println!("CONTAINER_HASH={} bytes={}",blake3::hash(raw),raw.len());
    let host=Host::new()?;
    unsafe {
        let factory:IDXGIFactory4=CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
        let adapter:IDXGIAdapter1=factory.EnumAdapterByLuid(host.device.GetAdapterLuid())?;
        let desc=adapter.GetDesc1()?;
        let name=String::from_utf16_lossy(&desc.Description);
        println!("GPU={} vendor={:04x} device={:04x}",name.trim_end_matches('\0'),desc.VendorId,desc.DeviceId);
        assert_eq!(desc.VendorId,0x10de);
        let mut opts=D3D12_FEATURE_DATA_D3D12_OPTIONS1::default();
        host.device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS1,(&raw mut opts).cast(),std::mem::size_of_val(&opts) as u32)?;
        println!("WAVES={}-{}",opts.WaveLaneCountMin,opts.WaveLaneCountMax);
        assert_eq!(opts.WaveLaneCountMax,32);
        emit::set_host_vendor(desc.VendorId);
        emit::set_host_max_wave(opts.WaveLaneCountMax);
    }
    emit::set_view_heap_limit(999999);
    emit::set_view_title_limit(606782);
    let translated=emit::translate(raw)?;
    println!("DXIL_BYTES={} RULES={:02x?}",translated.dxil.len(),emit::rules_for(raw));
    let out=std::path::Path::new(r"H:\Vi-Build\engine\pso-regression");
    std::fs::write(out.join("eae3498e6553afa8.container"),raw)?;
    std::fs::write(out.join(format!("{expected}.dxil")),&translated.dxil)?;
    match host.compute_pipeline(&translated){
        Ok((_root,_pso))=>{println!("PSO_CREATED eae3498e6553afa8");assert_ne!(expected,"fail");}
        Err(e)=>{println!("PSO_REFUSED eae3498e6553afa8 {e}");assert_eq!(expected,"fail");}
    }
    Ok(())
}
