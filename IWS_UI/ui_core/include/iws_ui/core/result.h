#pragma once
#include <optional>
#include <string>
#include <utility>
#include <variant>

namespace iws::core {

// Error codes reuse backend codes (UI_AUTH_REQUIRED, API_RESPONSE_INVALID, ...) plus IWS-local UI_* codes.
struct Error {
  std::string code;
  std::string message;
  int http_status = 0;
};

template <class T>
class Result {
 public:
  Result(T value) : data_(std::move(value)) {}
  Result(Error error) : data_(std::move(error)) {}

  bool ok() const noexcept { return data_.index() == 0; }
  explicit operator bool() const noexcept { return ok(); }

  T& value() & { return std::get<0>(data_); }
  const T& value() const& { return std::get<0>(data_); }
  T&& value() && { return std::get<0>(std::move(data_)); }

  const Error& error() const& { return std::get<1>(data_); }
  Error& error() & { return std::get<1>(data_); }

  T* operator->() { return &value(); }
  const T* operator->() const { return &value(); }
  T& operator*() { return value(); }
  const T& operator*() const { return value(); }

 private:
  std::variant<T, Error> data_;
};

template <>
class Result<void> {
 public:
  Result() noexcept = default;
  Result(Error error) : error_(std::move(error)) {}
  static Result success() { return Result(); }

  bool ok() const noexcept { return !error_.has_value(); }
  explicit operator bool() const noexcept { return ok(); }
  const Error& error() const { return *error_; }

 private:
  std::optional<Error> error_;
};

} // namespace iws::core
