#pragma once
// IWS UI compute protocol v1 — JSON-lines messages between the UI process (client) and a compute
// process (server). Header-only so both sides and tests share one encoder/decoder.
//
//   request : {"v":1,"id":<int>,"method":"<worker>.<method>","params":{...}}
//   result  : {"v":1,"id":<int>,"ok":true,"result":<any json>}
//   error   : {"v":1,"id":<int>,"ok":false,"error":{"code":"...","message":"...","http_status":<int>}}
//   event   : {"v":1,"event":"<name>","data":<any json>}}
//
// One message per line ('\n' terminated), UTF-8, on the compute process's stdin/stdout. The compute
// process writes diagnostics to stderr only. Limits: line <= 32 MiB (see kComputeMaxLineBytes).
#include <cstdint>
#include <string>
#include <string_view>

#include "iws_ui/core/json.h"
#include "iws_ui/core/result.h"

namespace iws::ui::management {

inline constexpr int kComputeProtocolVersion = 1;
inline constexpr std::size_t kComputeMaxLineBytes = 32u * 1024u * 1024u;

// Encodes a request line (no trailing newline).
inline std::string encode_request(std::int64_t id, std::string_view method,
                                  const core::json::Value& params) {
  core::json::Value message = core::json::Value::object();
  message.set("v", static_cast<std::int64_t>(kComputeProtocolVersion));
  message.set("id", id);
  message.set("method", std::string(method));
  message.set("params", params.is_object() ? params : core::json::Value::object());
  return message.dump();
}

// Encodes a success reply line.
inline std::string encode_result(std::int64_t id, const core::json::Value& result) {
  core::json::Value message = core::json::Value::object();
  message.set("v", static_cast<std::int64_t>(kComputeProtocolVersion));
  message.set("id", id);
  message.set("ok", true);
  message.set("result", result);
  return message.dump();
}

// Encodes an error reply line. `http_status` is omitted when zero.
inline std::string encode_error(std::int64_t id, const core::Error& error) {
  core::json::Value detail = core::json::Value::object();
  detail.set("code", error.code.empty() ? std::string("UI_COMPUTE_ERROR") : error.code);
  detail.set("message", error.message);
  if (error.http_status != 0) detail.set("http_status", static_cast<int64_t>(error.http_status));
  core::json::Value message = core::json::Value::object();
  message.set("v", static_cast<std::int64_t>(kComputeProtocolVersion));
  message.set("id", id);
  message.set("ok", false);
  message.set("error", detail);
  return message.dump();
}

// Encodes an unsolicited event line (e.g. "log", "progress").
inline std::string encode_event(std::string_view name, const core::json::Value& data) {
  core::json::Value message = core::json::Value::object();
  message.set("v", static_cast<std::int64_t>(kComputeProtocolVersion));
  message.set("event", std::string(name));
  message.set("data", data);
  return message.dump();
}

// A decoded line: request (server side), reply (client side) or event (both).
struct ComputeMessage {
  enum class Kind { Invalid, Request, Reply, Event };
  Kind kind = Kind::Invalid;

  std::int64_t id = 0;

  // Request
  std::string method;
  core::json::Value params = core::json::Value::object();

  // Reply
  bool ok = false;
  core::json::Value result;
  core::Error error;

  // Event
  std::string event;
  core::json::Value data;

  std::string parse_error;
};

inline ComputeMessage decode(std::string_view line) {
  ComputeMessage message;
  const auto parsed = core::json::parse(line);
  if (!parsed.ok()) {
    message.parse_error = parsed.error().message;
    return message;
  }
  const core::json::Value& value = parsed.value();
  if (!value.is_object()) {
    message.parse_error = "message is not an object";
    return message;
  }
  if (const core::json::Value* id = value.find("id")) {
    message.id = id->as_int(0);
  }
  if (const core::json::Value* event = value.find("event"); event && event->is_string()) {
    message.kind = ComputeMessage::Kind::Event;
    message.event = event->as_string();
    if (const core::json::Value* data = value.find("data")) message.data = *data;
    return message;
  }
  if (const core::json::Value* method = value.find("method"); method && method->is_string()) {
    message.kind = ComputeMessage::Kind::Request;
    message.method = method->as_string();
    if (const core::json::Value* params = value.find("params"); params && params->is_object()) {
      message.params = *params;
    }
    return message;
  }
  if (const core::json::Value* ok = value.find("ok"); ok && ok->is_bool()) {
    message.kind = ComputeMessage::Kind::Reply;
    message.ok = ok->as_bool();
    if (message.ok) {
      if (const core::json::Value* result = value.find("result")) message.result = *result;
    } else if (const core::json::Value* error = value.find("error"); error && error->is_object()) {
      if (const core::json::Value* code = error->find("code"); code && code->is_string()) {
        message.error.code = code->as_string();
      }
      if (const core::json::Value* message_text = error->find("message");
          message_text && message_text->is_string()) {
        message.error.message = message_text->as_string();
      }
      if (const core::json::Value* status = error->find("http_status"); status && status->is_int()) {
        message.error.http_status = static_cast<int>(status->as_int());
      }
    } else {
      message.error.code = "UI_COMPUTE_ERROR";
    }
    return message;
  }
  message.parse_error = "unrecognised message shape";
  return message;
}

} // namespace iws::ui::management
