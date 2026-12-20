//! Empaquette les icônes PNG (assets/icon-*.png) dans une section PE `.rsrc`
//! (#RT_ICON + #RT_GROUP_ICON), sans windres/rc.
//!
//! On génère un petit objet COFF (x86-64) contenant la section `.rsrc` et des
//! relocations ADDR32NB aux emplacements des RVAs (OffsetToData), que le linker
//! (ld GNU) résout quand il place la section. Le linker expose ensuite
//! automatiquement `.rsrc` dans le DataDirectory Resource du PE.

use std::env;
use std::fs;
use std::path::PathBuf;

/// Tailles générées, dans l'ordre (ID de ressource = index + 1).
const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

const IMAGE_REL_AMD64_ADDR32NB: u16 = 0x0003;

fn put_u16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn put_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn dir_header(r: &mut Vec<u8>, id_entries: u16) {
    put_u32(r, 0); // Characteristics
    put_u32(r, 0); // TimeDateStamp
    put_u16(r, 0); // MajorVersion
    put_u16(r, 0); // MinorVersion
    put_u16(r, 0); // NumberOfNamedEntries
    put_u16(r, id_entries);
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());

    let mut imgs: Vec<(u32, Vec<u8>)> = Vec::new();
    for &size in &SIZES {
        let p = manifest.join("assets").join(format!("icon-{size}.png"));
        println!("cargo:rerun-if-changed={}", p.display());
        let bytes = fs::read(&p).unwrap_or_else(|e| panic!("{} introuvable : {e}", p.display()));
        imgs.push((size, bytes));
    }
    let n = imgs.len();

    // --- Calcul des offsets (relatifs au début de la section) ---
    let icon_dir_off: u32 = 32; // racine = 16 + 2*8 octets
    let icon_dir_size: u32 = 16 + 8 * n as u32;
    let group_dir_off: u32 = icon_dir_off + icon_dir_size;
    let group_dir_size: u32 = 16 + 8; // 1 entrée
    let icon_de_off: u32 = group_dir_off + group_dir_size;
    let icon_de_size: u32 = 16 * n as u32;
    let group_de_off: u32 = icon_de_off + icon_de_size;
    let data_start: u32 = group_de_off + 16;

    // --- Données GRPICONDIR (groupe d'icônes, ID 1) ---
    let mut group: Vec<u8> = Vec::new();
    put_u16(&mut group, 0); // reserved
    put_u16(&mut group, 1); // type = icon
    put_u16(&mut group, n as u16);
    for (i, (size, png)) in imgs.iter().enumerate() {
        let dim: u8 = if *size >= 256 { 0 } else { *size as u8 };
        group.push(dim); // bWidth
        group.push(dim); // bHeight
        group.push(0); // bColorCount
        group.push(0); // bReserved
        put_u16(&mut group, 1); // wPlanes
        put_u16(&mut group, 32); // wBitCount
        put_u32(&mut group, png.len() as u32); // dwBytesInRes
        put_u16(&mut group, (i + 1) as u16); // nID
    }

    // --- Blob de données (images PNG alignées sur 4 octets, puis groupe) ---
    // Les offsets stockés ici sont relatifs à la section : la relocation
    // ADDR32NB ajoute la RVA de la section.
    let mut data: Vec<u8> = Vec::new();
    let mut data_offsets: Vec<u32> = Vec::new();
    for (_, png) in &imgs {
        data_offsets.push(data_start + data.len() as u32);
        data.extend_from_slice(png);
        while data.len() % 4 != 0 {
            data.push(0);
        }
    }
    let group_off = data_start + data.len() as u32;
    data.extend_from_slice(&group);
    while data.len() % 4 != 0 {
        data.push(0);
    }

    // --- Arborescence de ressources ---
    let mut r: Vec<u8> = Vec::new();
    // Racine : type 3 (RT_ICON) puis type 14 (RT_GROUP_ICON)
    dir_header(&mut r, 2);
    put_u32(&mut r, 3);
    put_u32(&mut r, 0x8000_0000 | icon_dir_off);
    put_u32(&mut r, 14);
    put_u32(&mut r, 0x8000_0000 | group_dir_off);

    // Répertoire RT_ICON : n entrées (ID 1..n)
    dir_header(&mut r, n as u16);
    for i in 0..n {
        put_u32(&mut r, (i + 1) as u32);
        put_u32(&mut r, icon_de_off + 16 * i as u32);
    }

    // Répertoire RT_GROUP_ICON : 1 entrée (ID 1)
    dir_header(&mut r, 1);
    put_u32(&mut r, 1);
    put_u32(&mut r, group_de_off);

    // IMAGE_RESOURCE_DATA_ENTRY des icônes (OffsetToData = offset section,
    // relocalisé en RVA par le linker)
    let mut relocs: Vec<u32> = Vec::new();
    for i in 0..n {
        relocs.push(r.len() as u32);
        put_u32(&mut r, data_offsets[i]);
        put_u32(&mut r, imgs[i].1.len() as u32);
        put_u32(&mut r, 0); // CodePage
        put_u32(&mut r, 0); // Reserved
    }

    // IMAGE_RESOURCE_DATA_ENTRY du groupe
    relocs.push(r.len() as u32);
    put_u32(&mut r, group_off);
    put_u32(&mut r, group.len() as u32);
    put_u32(&mut r, 0);
    put_u32(&mut r, 0);

    assert_eq!(r.len() as u32, data_start);
    r.extend_from_slice(&data);
    while r.len() % 4 != 0 {
        r.push(0);
    }

    // --- Objet COFF (PE x86-64) : 1 section .rsrc + relocations ADDR32NB ---
    let sec_len = r.len() as u32;
    let nreloc = relocs.len() as u16;

    let header_size: u32 = 20;
    let sh_size: u32 = 40;
    let raw_ptr: u32 = header_size + sh_size;
    let reloc_ptr: u32 = raw_ptr + sec_len;
    let sym_ptr: u32 = reloc_ptr + nreloc as u32 * 10;

    let mut obj: Vec<u8> = Vec::new();
    // IMAGE_FILE_HEADER
    put_u16(&mut obj, 0x8664); // Machine = AMD64
    put_u16(&mut obj, 1); // NumberOfSections
    put_u32(&mut obj, 0); // TimeDateStamp
    put_u32(&mut obj, sym_ptr); // PointerToSymbolTable
    put_u32(&mut obj, 1); // NumberOfSymbols
    put_u16(&mut obj, 0); // SizeOfOptionalHeader
    put_u16(&mut obj, 0); // Characteristics

    // IMAGE_SECTION_HEADER
    obj.extend_from_slice(b".rsrc\0\0\0");
    put_u32(&mut obj, 0); // VirtualSize
    put_u32(&mut obj, 0); // VirtualAddress
    put_u32(&mut obj, sec_len); // SizeOfRawData
    put_u32(&mut obj, raw_ptr); // PointerToRawData
    put_u32(&mut obj, reloc_ptr); // PointerToRelocations
    put_u32(&mut obj, 0); // PointerToLinenumbers
    put_u16(&mut obj, nreloc); // NumberOfRelocations
    put_u16(&mut obj, 0); // NumberOfLinenumbers
    put_u32(&mut obj, 0x4000_0040); // INITIALIZED_DATA | MEM_READ

    assert_eq!(obj.len() as u32, raw_ptr);
    obj.extend_from_slice(&r);
    assert_eq!(obj.len() as u32, reloc_ptr);

    // IMAGE_RELOCATION (10 octets chacune) vers le symbole de section (index 0)
    for off in &relocs {
        put_u32(&mut obj, *off);
        put_u32(&mut obj, 0); // SymbolTableIndex = symbole de section .rsrc
        put_u16(&mut obj, IMAGE_REL_AMD64_ADDR32NB);
    }
    assert_eq!(obj.len() as u32, sym_ptr);

    // Symbole de section (18 octets)
    obj.extend_from_slice(b".rsrc\0\0\0");
    put_u32(&mut obj, 0); // Value
    put_u16(&mut obj, 1); // SectionNumber
    put_u16(&mut obj, 0); // Type
    obj.push(3); // StorageClass = IMAGE_SYM_CLASS_STATIC
    obj.push(0); // NumberOfAuxSymbols
                 // Table des chaînes (vide, taille incluse)
    put_u32(&mut obj, 4);

    let obj_path = out.join("sans_veille_rsrc.obj");
    fs::write(&obj_path, &obj).unwrap();
    println!("cargo:rustc-link-arg={}", obj_path.display());
}
