# brood

LSP server for the Nest programming language.

## Build

```sh
cargo build --release
```

The binary will be at `target/release/brood`.

## Usage

Configure your editor to run `brood` as an LSP server for files with the `.nest` extension, using stdio transport.

### Neovim (nvim-lspconfig)

```lua
vim.api.nvim_create_autocmd("FileType", {
    pattern = "nest",
    callback = function()
        vim.lsp.start({
            name = "brood",
            cmd = { "/path/to/brood" },
        })
    end,
})
```

## License

GPL-3.0
