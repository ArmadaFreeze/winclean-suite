# Contributing to WinClean Suite

## How to contribute

1. Fork the repository
2. Create a new branch (`git checkout -b feature/foo`)
3. Make your changes
4. Run tests (`cargo test --workspace`)
5. Run clippy (`cargo clippy --workspace --all-targets -- -D warnings`)
6. Format code (`cargo fmt --all -- --check`)
7. Commit your changes (`git commit -m "feat: add foo"`)
8. Push to your branch (`git push origin feature/foo`)
9. Open a Pull Request

## Development guidelines

- Follow Rust conventions
- Write safe-by-default code
- Add unit tests for new functions
- Update documentation if needed
- respect the project's ADRs (Architecture Decision Records)