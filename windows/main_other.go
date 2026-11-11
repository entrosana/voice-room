//go:build !windows

package main

// Voice Room for Windows only runs on Windows (main.go). This empty main lets
// "go test" check logic.go on Linux.
func main() {}
